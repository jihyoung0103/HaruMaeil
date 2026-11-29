/** a가 b보다 새 버전인가. "0.10.0" > "0.9.1". 숫자 아닌 꼬리(-beta 등)는 무시 */
export function isNewer(a: string, b: string): boolean {
  const n = (v: string) => v.split('.').map((x) => parseInt(x) || 0);
  const [x, y] = [n(a), n(b)];
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) > (y[i] ?? 0);
  }
  return false;
}
