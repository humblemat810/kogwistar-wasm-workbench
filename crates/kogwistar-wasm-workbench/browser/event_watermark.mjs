// Event watermark and gap recovery for PGlite replay.

export function createEventWatermark({ namespace, store }) {
  const state = { lastSeq: 0, updatedAt: 0 };

  const load = async () => {
    const row = await store.readWatermark(namespace);
    if (row) {
      state.lastSeq = row.last_seq;
      state.updatedAt = row.updated_at;
    }
    return state.lastSeq;
  };

  const advance = (seq) => {
    if (seq > state.lastSeq) {
      state.lastSeq = seq;
      state.updatedAt = Date.now();
    }
  };

  // Replay events from lastSeq+1. Detects gaps and recovers missing sequences.
  const replay = async ({ limit = 128, onEvent, onGapRecovered }) => {
    const startSeq = state.lastSeq + 1;
    const batch = await store.replayEvents(namespace, { after_seq: state.lastSeq, limit });

    if (batch.events.length === 0) return { recovered: 0, replayed: 0, from: startSeq, through: state.lastSeq };

    // Gap detection: expected startSeq, actual first event seq
    let gapRecovered = 0;
    if (batch.events[0].seq !== startSeq) {
      const missingStart = startSeq;
      const missingEnd = batch.events[0].seq - 1;
      // Request missing sequences
      const gapBatch = await store.replayEvents(namespace, { after_seq: state.lastSeq, limit: missingEnd - missingStart + 1 });
      for (const ev of gapBatch.events) {
        await onEvent(ev);
        advance(ev.seq);
        gapRecovered += 1;
      }
      if (onGapRecovered) onGapRecovered({ from: missingStart, through: missingEnd, count: gapRecovered });
    }

    for (const ev of batch.events) {
      await onEvent(ev);
      advance(ev.seq);
    }

    return { recovered: gapRecovered, replayed: batch.events.length, from: startSeq, through: state.lastSeq };
  };

  const getWatermark = () => ({ ...state });

  return { load, advance, replay, getWatermark };
}

