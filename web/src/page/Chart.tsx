// Who gets what for any total: the whole rule of the schedule in one picture.

import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import { formatAmount, ONE } from '../lib/amounts';
import type { Engine, Share } from '../lib/engine';
import { shortName } from './people';

const HEIGHT = 330;
const EDGE = { left: 52, right: 12, top: 14, bottom: 30 };
const STEPS = 100;

/** A round number above. */
function roundUp(value: number): number {
  const size = 10 ** Math.floor(Math.log10(value));
  return size * [1, 1.5, 2, 3, 4, 5, 6, 8, 10].find((one) => one * size >= value)!;
}

const short = (value: number) => (value >= 10_000 ? `${value / 1000}K` : value.toLocaleString('en-US'));

interface Props {
  engine: Engine;
  file: Uint8Array;
  /** In units. */
  total: bigint;
  received: bigint;
  onTotal: (total: bigint) => void;
  most: number;
  colour: (address: string) => string;
}

export function rangeFor(received: bigint, example: bigint): number {
  return roundUp((Number(received > example ? received : example) / Number(ONE)) * 2);
}

export function Chart({ engine, file, total, received, onTotal, most, colour }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(640);
  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    observer.observe(box.current!);
    return () => observer.disconnect();
  }, []);

  const points = useMemo(
    () =>
      Array.from({ length: STEPS + 1 }, (_, i) => {
        const x = (most * i) / STEPS;
        const shares = engine.dues(file, BigInt(Math.round(x * 100)) * (ONE / 100n)) ?? [];
        return { x, dues: shares.map(({ due }) => Number(due) / Number(ONE)) };
      }),
    [engine, file, most],
  );
  const shares: Share[] = useMemo(() => engine.dues(file, total) ?? [], [engine, file, total]);

  const inner = { width: width - EDGE.left - EDGE.right, height: HEIGHT - EDGE.top - EDGE.bottom };
  const x = (value: number) => EDGE.left + (value / most) * inner.width;
  const y = (value: number) => EDGE.top + inner.height - (value / most) * inner.height;
  const dollars = Math.min(Number(total) / Number(ONE), most);

  const bands = (points[0]?.dues ?? []).map((_, line) => {
    const under = points.map(({ dues }) => dues.slice(0, line).reduce((sum, due) => sum + due, 0));
    const top = points.map(({ dues }, i) => under[i] + dues[line]);
    const path = [
      ...points.map((point, i) => `${x(point.x)},${y(top[i])}`),
      ...points.map((point, i) => `${x(point.x)},${y(under[i])}`).reverse(),
    ];
    // Its name goes inside, on the right, if the band is thick enough all along the text.
    const text = shares[line] ? shortName(shares[line].name) : '';
    const from = Math.max(0, STEPS - Math.ceil(((text.length * 8 + 16) / inner.width) * STEPS));
    const highest = Math.max(y(top[from]), y(top[STEPS]));
    const lowest = Math.min(y(under[from]), y(under[STEPS]));
    const name = lowest - highest > 15 ? { text, y: (highest + lowest) / 2 + 5 } : null;
    return { path: `M${path.join('L')}Z`, name };
  });

  const point = (event: PointerEvent) => {
    const at = event.clientX - box.current!.getBoundingClientRect().left;
    const value = Math.min(most, Math.max(0, ((at - EDGE.left) / inner.width) * most));
    const step = most / 200;
    onTotal(BigInt(Math.round((Math.round(value / step) * step + Number.EPSILON) * 100)) * (ONE / 100n));
  };

  const ticks = [0, 0.25, 0.5, 0.75, 1].map((part) => part * most);
  let filled = 0;
  return (
    <div
      class="chart"
      ref={box}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        point(event);
      }}
      onPointerMove={(event) => event.buttons > 0 && point(event)}
    >
      <svg width={width} height={HEIGHT} role="img" aria-label="Share of each person for any total received">
        {ticks.map((tick) => (
          <g key={tick}>
            <line class="rule" x1={EDGE.left} x2={width - EDGE.right} y1={y(tick)} y2={y(tick)} />
            <text x={EDGE.left - 8} y={y(tick) + 4} text-anchor="end">
              {short(tick)}
            </text>
            <text x={x(tick)} y={HEIGHT - 8} text-anchor={tick === most ? 'end' : 'middle'}>
              {short(tick)}
            </text>
          </g>
        ))}
        {bands.map(({ path }, line) => (
          <path key={line} class="band" d={path} fill={shares[line] && colour(shares[line].address)} />
        ))}
        {bands.map(
          ({ name }, line) =>
            name && (
              <text key={line} class="name" x={width - EDGE.right - 8} y={name.y} text-anchor="end">
                {name.text}
              </text>
            ),
        )}
        {received > 0n && Number(received) / Number(ONE) <= most && (
          <g class="received">
            <line
              x1={x(Number(received) / Number(ONE))}
              x2={x(Number(received) / Number(ONE))}
              y1={EDGE.top}
              y2={y(0)}
            />
          </g>
        )}
        <g class="cursor">
          <line x1={x(dollars)} x2={x(dollars)} y1={EDGE.top - 6} y2={y(0)} />
          {shares.map(({ due, address }) => {
            filled += Number(due) / Number(ONE);
            return (
              due > 0n && (
                <circle key={address} cx={x(dollars)} cy={y(filled)} r={4.5} fill={colour(address)} />
              )
            );
          })}
        </g>
      </svg>
      <label class="slider">
        <span class="sr">Total received</span>
        <input
          type="range"
          min={0}
          max={most}
          step={most / 200}
          value={dollars}
          aria-valuetext={formatAmount(total)}
          onInput={(event) =>
            onTotal(BigInt(Math.round(Number(event.currentTarget.value) * 100)) * (ONE / 100n))
          }
        />
      </label>
    </div>
  );
}
