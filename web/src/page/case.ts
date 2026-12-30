// What the contract knows, kept up to date.

import { useCallback, useEffect, useRef, useState } from 'preact/hooks';
import { toHex } from '../lib/bytes';
import { Unreachable } from '../lib/network';
import type { Proposal, Schedule, Status, Version } from '../lib/schedule';

export interface Waiting {
  hash: Uint8Array;
  proposal: Proposal;
  file: Uint8Array;
}

export interface Case {
  status: Status;
  active?: { number: number; version: Version; file: Uint8Array };
  waiting: Waiting[];
}

export type Trouble = 'unreachable' | 'unknown';

const EVERY = 20_000;

export function useCase(schedule: Schedule | null) {
  const [known, setKnown] = useState<Case | null>(null);
  const [trouble, setTrouble] = useState<Trouble | null>(null);
  // Signed files never change: each is downloaded once.
  const files = useRef(new Map<string, Uint8Array>());
  const turn = useRef(0);

  const refresh = useCallback(async () => {
    if (!schedule) return;
    const mine = ++turn.current;
    const fileOf = async (review: Version['review']) => {
      const key = toHex(review.file_hash);
      const file = files.current.get(key) ?? (await schedule.file(review));
      files.current.set(key, file);
      return file;
    };
    try {
      const status = await schedule.status();
      const [version, ...proposals] = await Promise.all([
        status.version > 0 ? schedule.version(status.version) : null,
        ...status.waiting.map((hash) => schedule.proposal(hash)),
      ]);
      const current = proposals
        .map((proposal, i) => ({ proposal: proposal as Proposal, hash: status.waiting[i] }))
        .filter(({ proposal }) => proposal && Number(proposal.expires_at) * 1000 > Date.now());
      const waiting = await Promise.all(
        current.map(async (one) => ({ ...one, file: await fileOf(one.proposal.review) })),
      );
      const active = version
        ? { number: status.version, version: version as Version, file: await fileOf(version.review) }
        : undefined;
      if (mine !== turn.current) return;
      setKnown({ status, active, waiting });
      setTrouble(null);
    } catch (error) {
      if (mine !== turn.current) return;
      console.warn(error);
      setTrouble(error instanceof Unreachable ? 'unreachable' : 'unknown');
    }
  }, [schedule]);

  useEffect(() => {
    setKnown(null);
    setTrouble(null);
    void refresh();
    const update = () => document.visibilityState === 'visible' && void refresh();
    const timer = setInterval(update, EVERY);
    document.addEventListener('visibilitychange', update);
    return () => {
      clearInterval(timer);
      document.removeEventListener('visibilitychange', update);
    };
  }, [refresh]);

  return { known, trouble, refresh };
}
