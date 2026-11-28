#!/usr/bin/env python3
"""Feed a WAV through the duplex websocket and print the measured fields.

Does not bind a port and does not invent a number. A field that did not
arrive is printed as "not measured". Mood frames every 80 ms are ignored.
The run ends on reply_done, on barge_in when --barge is set, or at 15 s.

Usage:
  smoke-duplex.py WAV [--port 7881] [--barge WAV]

Exit:
  0  the socket accepted the wav and the three fields were printed
  1  could not connect or the handshake failed
  2  the wav could not be read
  3  --barge was set and no barge_in event arrived
"""

import argparse
import base64
import json
import os
import socket
import struct
import sys
import time
import wave


FRAME = 1280


def read_wav(path):
    try:
        with wave.open(path, "rb") as wf:
            if wf.getsampwidth() != 2:
                raise ValueError("need 16-bit PCM")
            rate = wf.getframerate()
            channels = wf.getnchannels()
            raw = wf.readframes(wf.getnframes())
    except (OSError, wave.Error, ValueError) as err:
        print(f"smoke-duplex: {path}: {err}", file=sys.stderr)
        return None
    samples = list(struct.unpack("<" + "h" * (len(raw) // 2), raw))
    if channels > 1:
        samples = [
            sum(samples[i : i + channels]) // channels
            for i in range(0, len(samples) - channels + 1, channels)
        ]
    if rate != 16000 and rate > 0:
        step = rate / 16000
        out = []
        pos = 0.0
        while int(pos) < len(samples) - 1:
            i = int(pos)
            frac = pos - i
            out.append(int(samples[i] + (samples[i + 1] - samples[i]) * frac))
            pos += step
        samples = out
    return samples


def ws_send(sock, opcode, payload):
    mask = os.urandom(4)
    n = len(payload)
    head = bytearray([0x80 | opcode])
    if n < 126:
        head.append(0x80 | n)
    elif n < 65536:
        head.append(0x80 | 126)
        head += struct.pack(">H", n)
    else:
        head.append(0x80 | 127)
        head += struct.pack(">Q", n)
    masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    sock.sendall(bytes(head) + mask + masked)


def ws_recv(sock):
    def recvn(n):
        buf = b""
        while len(buf) < n:
            chunk = sock.recv(n - len(buf))
            if not chunk:
                return None
            buf += chunk
        return buf

    head = recvn(2)
    if head is None:
        return None
    opcode = head[0] & 0x0F
    length = head[1] & 0x7F
    if length == 126:
        ext = recvn(2)
        if ext is None:
            return None
        length = struct.unpack(">H", ext)[0]
    elif length == 127:
        ext = recvn(8)
        if ext is None:
            return None
        length = struct.unpack(">Q", ext)[0]
    payload = recvn(length) if length else b""
    if payload is None:
        return None
    return opcode, payload


def pcm_frame(samples, seq):
    body = struct.pack("<" + "h" * len(samples), *samples)
    # GS, version 1, mic, 16 kHz
    head = struct.pack("<BBBBBBH", 71, 83, 1, 0, 1, 0, seq & 0xFFFF)
    return head + body


def chunks(samples):
    out = []
    i = 0
    while i < len(samples):
        frame = samples[i : i + FRAME]
        if len(frame) < FRAME:
            frame = frame + [0] * (FRAME - len(frame))
        out.append(frame)
        i += FRAME
    return out


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("wav")
    parser.add_argument("--port", type=int, default=7881)
    parser.add_argument("--barge")
    args = parser.parse_args()
    samples = read_wav(args.wav)
    if samples is None:
        return 2
    barge = None
    if args.barge:
        barge = read_wav(args.barge)
        if barge is None:
            return 2
    sock = socket.create_connection(("127.0.0.1", args.port), timeout=5)
    key = base64.b64encode(os.urandom(16)).decode()
    req = (
        f"GET /v1/samantha HTTP/1.1\r\n"
        f"Host: 127.0.0.1:{args.port}\r\n"
        "Upgrade: websocket\r\n"
        "Connection: Upgrade\r\n"
        f"Sec-WebSocket-Key: {key}\r\n"
        "Sec-WebSocket-Version: 13\r\n\r\n"
    )
    sock.sendall(req.encode())
    buf = b""
    while b"\r\n\r\n" not in buf:
        chunk = sock.recv(4096)
        if not chunk:
            print("smoke-duplex: handshake closed", file=sys.stderr)
            return 1
        buf += chunk
    status = buf.split(b"\r\n", 1)[0]
    if b" 101 " not in status:
        print(f"smoke-duplex: {status.decode(errors='replace')}", file=sys.stderr)
        return 1
    ws_send(sock, 1, b'{"type":"hello"}')
    first_audio = None
    gap = None
    barge_ms = None
    speak = False
    reply_done = False
    seq = 0
    sock.settimeout(0.05)
    deadline = time.monotonic() + 15.0
    pending = chunks(samples) + chunks([0] * (FRAME * 8))
    barge_frames = chunks(barge) if barge else []
    barge_sent = False

    def take_text(payload):
        nonlocal first_audio, gap, barge_ms, speak, reply_done
        try:
            event = json.loads(payload.decode())
        except json.JSONDecodeError:
            return
        if event.get("type") != "duplex":
            return
        name = event.get("event")
        if name == "first_audio" and first_audio is None:
            first_audio = event.get("first_audio_ms")
        if name == "speak_start" and gap is None:
            gap = event.get("gap_ms")
            speak = True
        if name == "barge_in" and barge_ms is None:
            barge_ms = event.get("stop_ms")
        if name == "reply_done":
            reply_done = True

    def pump():
        while True:
            try:
                msg = ws_recv(sock)
            except socket.timeout:
                return
            if msg is None:
                return
            opcode, payload = msg
            if opcode == 1:
                take_text(payload)

    while time.monotonic() < deadline:
        if pending and not (barge and speak and not barge_sent):
            seq += 1
            ws_send(sock, 2, pcm_frame(pending.pop(0), seq))
        elif barge and speak and not barge_sent:
            for frame in barge_frames:
                seq += 1
                ws_send(sock, 2, pcm_frame(frame, seq))
                pump()
            barge_sent = True
        else:
            time.sleep(0.02)
        pump()
        if barge and barge_sent and barge_ms is not None:
            break
        if not barge and reply_done:
            break
        if not pending and not barge and reply_done:
            break
    sock.close()

    def show(name, value):
        if value is None:
            print(f"{name}=not measured")
        else:
            print(f"{name}={value}")

    show("first_audio_ms", first_audio)
    show("gap_ms", gap)
    show("barge_ms", barge_ms)
    if args.barge and barge_ms is None:
        return 3
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except OSError as err:
        print(f"smoke-duplex: {err}", file=sys.stderr)
        sys.exit(1)
