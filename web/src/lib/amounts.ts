// Amounts are whole numbers of units: 1 dollar is 10,000,000 units.

const DECIMALS = 7;
export const ONE = 10n ** BigInt(DECIMALS);

/** `18400` units of a dollar as `18,400`, and `0.5` as `0.50`. Never rounded. */
export function formatAmount(units: bigint): string {
  const size = units < 0n ? -units : units;
  const whole = (size / ONE).toString().replace(/\B(?=(\d{3})+$)/g, ',');
  const cents = (size % ONE).toString().padStart(DECIMALS, '0').replace(/0+$/, '');
  return `${units < 0n ? '−' : ''}${whole}${cents && `.${cents.padEnd(2, '0')}`}`;
}

/** With its sign, for what someone wins or loses. */
export function formatChange(units: bigint): string {
  return units > 0n ? `+${formatAmount(units)}` : formatAmount(units);
}

/** What a person types: `18,400.50`. `null` if it is not an amount above zero. */
export function parseAmount(text: string): bigint | null {
  const match = /^(\d+)(?:\.(\d{1,7}))?$/.exec(text.replace(/[\s,]/g, ''));
  if (!match || match[1].length > 12) return null;
  const units = BigInt(match[1]) * ONE + BigInt((match[2] ?? '').padEnd(DECIMALS, '0'));
  return units > 0n ? units : null;
}
