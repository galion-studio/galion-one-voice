// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Unit tests. Filesystem work stays in temporary directories.
//! Run on the laptop: `cargo test` from `horbm-core/horbm-actions`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use horbm_actions::{
    disk_and_uptime_from, find_files, local_note_append_at, local_time_from, ActionError, Actions,
    LocalTime, PermissionManifest, NOTES_FILE_NAME,
};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "horbm-actions-{label}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("scratch dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn manifest_for(root: &Path) -> PermissionManifest {
    PermissionManifest::new([root]).expect("manifest")
}

fn stamp() -> LocalTime {
    LocalTime {
        unix_secs: 1_767_000_000,
        offset_secs: 0,
        iso8601: "2025-12-29T05:20:00+00:00".to_string(),
    }
}

fn write_file(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("parent");
    }
    fs::write(path, body).expect("write");
}

fn tzif_header(version: u8, timecnt: i32, typecnt: i32, charcnt: i32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"TZif");
    out.push(version);
    out.extend_from_slice(&[0u8; 15]);
    out.extend_from_slice(&0i32.to_be_bytes());
    out.extend_from_slice(&0i32.to_be_bytes());
    out.extend_from_slice(&0i32.to_be_bytes());
    out.extend_from_slice(&timecnt.to_be_bytes());
    out.extend_from_slice(&typecnt.to_be_bytes());
    out.extend_from_slice(&charcnt.to_be_bytes());
    out
}

fn tzif_v1(offset_secs: i32) -> Vec<u8> {
    let mut out = tzif_header(0, 0, 1, 4);
    out.extend_from_slice(&offset_secs.to_be_bytes());
    out.push(0);
    out.push(0);
    out.extend_from_slice(b"TEST");
    out
}

fn tzif_v2(offset_secs: i32, transition: Option<i64>) -> Vec<u8> {
    let timecnt = if transition.is_some() { 1 } else { 0 };
    let mut out = tzif_header(b'2', timecnt, 1, 4);
    if let Some(when) = transition {
        out.extend_from_slice(&(when as i32).to_be_bytes());
        out.push(0);
    }
    out.extend_from_slice(&offset_secs.to_be_bytes());
    out.push(0);
    out.push(0);
    out.extend_from_slice(b"TEST");

    out.extend_from_slice(&tzif_header(b'2', timecnt, 1, 4));
    if let Some(when) = transition {
        out.extend_from_slice(&when.to_be_bytes());
        out.push(0);
    }
    out.extend_from_slice(&offset_secs.to_be_bytes());
    out.push(0);
    out.push(0);
    out.extend_from_slice(b"TEST");
    out.extend_from_slice(b"\nUTC0\n");
    out
}

#[test]
fn manifest_rejects_filesystem_root() {
    let err = PermissionManifest::new(["/"]).unwrap_err();
    match err {
        ActionError::ForbiddenRoot { path } => assert_eq!(path, PathBuf::from("/")),
        other => panic!("expected ForbiddenRoot, got {other}"),
    }
}

#[test]
fn manifest_rejects_missing_root() {
    let scratch = Scratch::new("missing-root");
    let missing = scratch.path().join("does-not-exist");
    let err = PermissionManifest::new([&missing]).unwrap_err();
    match err {
        ActionError::RootUnavailable { path } => assert_eq!(path, missing),
        other => panic!("expected RootUnavailable, got {other}"),
    }
}

#[test]
fn find_files_matches_name_inside_allowlisted_root() {
    let scratch = Scratch::new("find-hit");
    write_file(&scratch.path().join("alpha-report.txt"), "a");
    write_file(&scratch.path().join("nested").join("beta-report.md"), "b");
    write_file(&scratch.path().join("other.bin"), "c");
    let manifest = manifest_for(scratch.path());

    let hits = find_files(&manifest, scratch.path(), "report", 10).expect("find");
    let names: Vec<String> = hits
        .iter()
        .map(|hit| {
            hit.path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert!(names.iter().any(|n| n == "alpha-report.txt"));
    assert!(names.iter().any(|n| n == "beta-report.md"));
    assert!(!names.iter().any(|n| n == "other.bin"));
}

#[test]
fn find_files_skips_git_and_target() {
    let scratch = Scratch::new("find-skip");
    write_file(&scratch.path().join("keep-query.txt"), "ok");
    write_file(
        &scratch.path().join(".git").join("keep-query.txt"),
        "hidden",
    );
    write_file(
        &scratch.path().join("target").join("keep-query.txt"),
        "built",
    );
    let manifest = manifest_for(scratch.path());

    let hits = find_files(&manifest, scratch.path(), "keep-query", 10).expect("find");
    assert_eq!(hits.len(), 1);
    assert!(hits[0].path.ends_with("keep-query.txt"));
    assert!(!hits[0].path.to_string_lossy().contains(".git"));
    assert!(!hits[0].path.to_string_lossy().contains("target"));
}

#[test]
fn find_files_respects_limit() {
    let scratch = Scratch::new("find-limit");
    write_file(&scratch.path().join("lim-a.txt"), "a");
    write_file(&scratch.path().join("lim-b.txt"), "b");
    write_file(&scratch.path().join("lim-c.txt"), "c");
    let manifest = manifest_for(scratch.path());

    let hits = find_files(&manifest, scratch.path(), "lim-", 2).expect("find");
    assert_eq!(hits.len(), 2);
}

#[test]
fn find_files_refuses_root_slash() {
    let scratch = Scratch::new("find-slash");
    let manifest = manifest_for(scratch.path());
    let err = find_files(&manifest, "/", "anything", 5).unwrap_err();
    match err {
        ActionError::ForbiddenRoot { path } => assert_eq!(path, PathBuf::from("/")),
        other => panic!("expected ForbiddenRoot, got {other}"),
    }
}

#[test]
fn find_files_refuses_path_outside_allowlist() {
    let allowed = Scratch::new("find-allowed");
    let outside = Scratch::new("find-outside");
    write_file(&outside.path().join("secret-query.txt"), "no");
    let manifest = manifest_for(allowed.path());

    let err = find_files(&manifest, outside.path(), "secret-query", 5).unwrap_err();
    match err {
        ActionError::NotAllowlisted { .. } => {}
        other => panic!("expected NotAllowlisted, got {other}"),
    }
}

#[test]
fn find_files_refuses_parent_escape_query() {
    let scratch = Scratch::new("find-query");
    let manifest = manifest_for(scratch.path());
    let err = find_files(&manifest, scratch.path(), "../etc", 5).unwrap_err();
    match err {
        ActionError::InvalidQuery { .. } => {}
        other => panic!("expected InvalidQuery, got {other}"),
    }
}

#[test]
fn find_files_does_not_follow_directory_symlink_outside_root() {
    let allowed = Scratch::new("find-symlink-root");
    let outside = Scratch::new("find-symlink-out");
    write_file(&outside.path().join("leak-query.txt"), "leak");
    let link = allowed.path().join("out-link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &link).expect("symlink");
    #[cfg(not(unix))]
    {
        let _ = link;
        return;
    }
    let manifest = manifest_for(allowed.path());
    let hits = find_files(&manifest, allowed.path(), "leak-query", 5).expect("find");
    assert!(hits.is_empty());
}

#[test]
fn note_append_adds_lines_and_keeps_existing_bytes() {
    let scratch = Scratch::new("notes");
    let notes = scratch.path().join(NOTES_FILE_NAME);
    write_file(&notes, "already here\n");
    let manifest = manifest_for(scratch.path());
    let clock = stamp();

    let first = local_note_append_at(&manifest, scratch.path(), "first note", &clock).expect("append");
    assert!(!first.created);
    let second =
        local_note_append_at(&manifest, scratch.path(), "second note", &clock).expect("append");
    assert!(!second.created);

    let body = fs::read_to_string(&notes).expect("read notes");
    assert!(body.starts_with("already here\n"));
    assert!(body.contains("first note"));
    assert!(body.contains("second note"));
    assert_eq!(body.matches("first note").count(), 1);
}

#[test]
fn note_append_creates_file_when_missing() {
    let scratch = Scratch::new("notes-create");
    let manifest = manifest_for(scratch.path());
    let result =
        local_note_append_at(&manifest, scratch.path(), "hello", &stamp()).expect("append");
    assert!(result.created);
    let body = fs::read_to_string(scratch.path().join(NOTES_FILE_NAME)).expect("read");
    assert!(body.contains("hello"));
}

#[test]
fn note_append_refuses_directory_outside_allowlist() {
    let allowed = Scratch::new("notes-allowed");
    let outside = Scratch::new("notes-outside");
    let manifest = manifest_for(allowed.path());
    let err = local_note_append_at(&manifest, outside.path(), "nope", &stamp()).unwrap_err();
    match err {
        ActionError::NotAllowlisted { .. } => {}
        other => panic!("expected NotAllowlisted, got {other}"),
    }
    assert!(!outside.path().join(NOTES_FILE_NAME).exists());
}

#[test]
fn note_append_refuses_symlink_notes_file() {
    let scratch = Scratch::new("notes-symlink");
    let target = scratch.path().join("other.txt");
    write_file(&target, "keep me\n");
    let notes = scratch.path().join(NOTES_FILE_NAME);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &notes).expect("symlink");
    #[cfg(not(unix))]
    {
        let _ = notes;
        return;
    }
    let manifest = manifest_for(scratch.path());
    let err = local_note_append_at(&manifest, scratch.path(), "nope", &stamp()).unwrap_err();
    match err {
        ActionError::NotesPathRefused { .. } => {}
        other => panic!("expected NotesPathRefused, got {other}"),
    }
    let body = fs::read_to_string(&target).expect("read target");
    assert_eq!(body, "keep me\n");
}

#[test]
fn disk_and_uptime_reads_fixture_proc_files() {
    let scratch = Scratch::new("proc");
    let uptime = scratch.path().join("uptime");
    let meminfo = scratch.path().join("meminfo");
    let mounts = scratch.path().join("mounts");
    write_file(&uptime, "12345.67 890.12\n");
    write_file(
        &meminfo,
        "MemTotal:       2048000 kB\nMemFree:         512000 kB\nMemAvailable:   1024000 kB\n",
    );
    let canon = fs::canonicalize(scratch.path()).expect("canon scratch");
    let mount_line = format!(
        "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 {} ext4 rw 0 0\n",
        canon.display()
    );
    write_file(&mounts, &mount_line);
    let manifest = manifest_for(scratch.path());

    let snap = disk_and_uptime_from(&manifest, &uptime, &meminfo, &mounts).expect("snapshot");
    assert_eq!(snap.uptime_secs, 12345.67);
    assert_eq!(snap.mem_total_kb, 2_048_000);
    assert_eq!(snap.mem_available_kb, 1_024_000);
    assert_eq!(snap.mem_free_kb, 512_000);
    assert_eq!(snap.mounts.len(), 1);
    assert_eq!(snap.mounts[0].mount_point, canon);
    assert_eq!(snap.mounts[0].fstype, "ext4");
}

#[test]
fn disk_and_uptime_errors_when_proc_file_missing() {
    let scratch = Scratch::new("proc-missing");
    let manifest = manifest_for(scratch.path());
    let missing = scratch.path().join("no-uptime");
    let meminfo = scratch.path().join("meminfo");
    let mounts = scratch.path().join("mounts");
    write_file(&meminfo, "MemTotal: 1 kB\nMemFree: 1 kB\n");
    write_file(&mounts, "/dev/sda1 / ext4 rw 0 0\n");
    let err = disk_and_uptime_from(&manifest, &missing, &meminfo, &mounts).unwrap_err();
    match err {
        ActionError::HostRead { path, .. } => assert_eq!(path, missing),
        other => panic!("expected HostRead, got {other}"),
    }
}

#[test]
fn disk_and_uptime_errors_when_memtotal_missing() {
    let scratch = Scratch::new("proc-parse");
    let uptime = scratch.path().join("uptime");
    let meminfo = scratch.path().join("meminfo");
    let mounts = scratch.path().join("mounts");
    write_file(&uptime, "1.0 2.0\n");
    write_file(&meminfo, "MemFree: 1 kB\n");
    write_file(&mounts, "");
    let manifest = manifest_for(scratch.path());
    let err = disk_and_uptime_from(&manifest, &uptime, &meminfo, &mounts).unwrap_err();
    match err {
        ActionError::HostParse { reason, .. } => assert!(reason.contains("MemTotal")),
        other => panic!("expected HostParse, got {other}"),
    }
}

#[test]
fn local_time_from_fixture_tzif() {
    let scratch = Scratch::new("tzif");
    let tz = scratch.path().join("localtime");
    fs::write(&tz, tzif_v1(3600)).expect("tzif");
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs() as i64;
    let reading = local_time_from(&tz).expect("local time");
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs() as i64;
    assert!(reading.unix_secs >= before && reading.unix_secs <= after);
    assert_eq!(reading.offset_secs, 3600);
    assert!(reading.iso8601.ends_with("+01:00"));
}

#[test]
fn local_time_from_fixture_tzif_v2() {
    let scratch = Scratch::new("tzif-v2");
    let tz = scratch.path().join("localtime");
    fs::write(&tz, tzif_v2(7200, Some(0))).expect("tzif v2");
    let reading = local_time_from(&tz).expect("local time");
    assert_eq!(reading.offset_secs, 7200);
    assert!(reading.iso8601.ends_with("+02:00"));
}

#[test]
fn local_time_from_missing_file_is_error() {
    let scratch = Scratch::new("tzif-missing");
    let missing = scratch.path().join("no-localtime");
    let err = local_time_from(&missing).unwrap_err();
    match err {
        ActionError::HostRead { path, .. } => assert_eq!(path, missing),
        other => panic!("expected HostRead, got {other}"),
    }
}

#[test]
fn actions_wrapper_uses_manifest() {
    let scratch = Scratch::new("wrapper");
    write_file(&scratch.path().join("wrap-query.txt"), "w");
    let actions = Actions::new(manifest_for(scratch.path()));
    let hits = actions
        .find_files(scratch.path(), "wrap-query", 5)
        .expect("find");
    assert_eq!(hits.len(), 1);
}

#[test]
fn note_append_does_not_truncate_when_opened_again() {
    let scratch = Scratch::new("notes-open");
    let notes = scratch.path().join(NOTES_FILE_NAME);
    {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&notes)
            .expect("seed");
        writeln!(file, "seed-line").expect("seed write");
    }
    let manifest = manifest_for(scratch.path());
    local_note_append_at(&manifest, scratch.path(), "after-seed", &stamp()).expect("append");
    let body = fs::read_to_string(&notes).expect("read");
    assert!(body.starts_with("seed-line\n"));
    assert!(body.contains("after-seed"));
}
