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

/** A number from a sheet, `18400.5`, as `18,400.5`. Any other text stays as it is. */
export function formatNumber(text: string): string {
  const [whole, decimals] = text.split('.');
  if (!/^-?\d+$/.test(whole) || !/^\d*$/.test(decimals ?? '')) return text;
  return whole.replace(/\B(?=(\d{3})+$)/g, ',') + (decimals ? `.${decimals.slice(0, DECIMALS)}` : '');
}

/** With its sign, for what someone wins or loses. */
export function formatChange(units: bigint): string {
  return units > 0n ? `+${formatAmount(units)}` : formatAmount(units);
}

/**
 * What a person types: `18,400.50`. `null` if it is not an amount above zero.
 *
 * A comma groups thousands. Anywhere else, as in `12,5`, it is the decimal comma of many
 * countries.
 */
export function parseAmount(text: string): bigint | null {
  const typed = text.replace(/\s/g, '');
  const grouped = /^[1-9]\d{0,2}(,\d{3})+(\.|$)/.test(typed);
  const match = /^(\d+)(?:\.(\d{1,7}))?$/.exec(grouped ? typed.replace(/,/g, '') : typed.replace(',', '.'));
  if (!match || match[1].length > 12) return null;
  const units = BigInt(match[1]) * ONE + BigInt((match[2] ?? '').padEnd(DECIMALS, '0'));
  return units > 0n ? units : null;
}
