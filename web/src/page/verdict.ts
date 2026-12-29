// What the contract will answer, worked out here by the same code.

import type { Comparison, Engine, Reading, Refusal } from '../lib/engine';

export type Forecast =
  | { kind: 'refused'; refusal: Refusal }
  | { kind: 'waiting' | 'active'; comparison: Comparison }
  | { kind: 'same' };

export function forecast(
  engine: Engine,
  active: Uint8Array | undefined,
  file: Uint8Array,
  reading: Reading,
  total: bigint,
): Forecast {
  if (reading.refused) return { kind: 'refused', refusal: reading.refused };
  const comparison = active && engine.compare(active, file, total);
  if (!comparison) return { kind: 'same' };
  if (comparison.changeCount === 0) return { kind: 'same' };
  return { kind: comparison.mustSign.length > 0 ? 'waiting' : 'active', comparison };
}
