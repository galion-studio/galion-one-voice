/* Thin C wrapper around Xiph FARGAN. Our file. MIT.
   The synthesis itself is vendor/opus (BSD-3-Clause). */
#include "fargan.h"

#include <stdlib.h>

typedef struct {
  FARGANState st;
  int started;
} M2Fargan;

M2Fargan *m2_fargan_new(void) {
  M2Fargan *m = (M2Fargan *)calloc(1, sizeof(*m));
  if (!m) {
    return NULL;
  }
  fargan_init(&m->st);
  /* fargan_init asserts on failure only when Opus assertions are on.
     A loaded model writes 40 output units (one 2.5 ms subframe). */
  if (m->st.model.sig_net_sig_dense_out.nb_outputs != FARGAN_SUBFRAME_SIZE) {
    free(m);
    return NULL;
  }
  return m;
}

void m2_fargan_free(M2Fargan *m) {
  free(m);
}

int m2_fargan_cont(M2Fargan *m, const float *pcm320, const float *features5x20) {
  if (!m || !pcm320 || !features5x20) {
    return -1;
  }
  fargan_cont(&m->st, pcm320, features5x20);
  m->started = 1;
  return 0;
}

int m2_fargan_frame(M2Fargan *m, const float *features20, float *pcm160) {
  if (!m || !m->started || !features20 || !pcm160) {
    return -1;
  }
  fargan_synthesize(&m->st, pcm160, features20);
  return 0;
}
