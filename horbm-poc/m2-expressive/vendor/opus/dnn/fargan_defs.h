/* fargan_defs.h — constants FARGAN reads from Opus headers this crate does not build.
   Values match xiph/opus ba1d664 (lpcnet.h, freq.h, pitchdnn.h). Not upstream Opus.
   Our file. MIT, same as the rest of G.A.L.I.O.N. */
#ifndef FARGAN_DEFS_H
#define FARGAN_DEFS_H

#include <math.h>
#include "arch.h"

#define NB_FEATURES 20
#define NB_TOTAL_FEATURES 36
#define NB_BANDS 18
#define PITCH_MIN_PERIOD 32
#define PITCH_MAX_PERIOD 256
#define LPCNET_FRAME_SIZE 160

/* nnet.c sizes scratch for every Opus model. Only FARGAN is linked. */
#define PLC_MAX_RNN_UNITS 0
#define DRED_MAX_RNN_NEURONS 0
#define DRED_MAX_CONV_INPUTS 0

#endif
