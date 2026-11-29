// node --experimental-strip-types src/lib/version.test.ts
import { isNewer } from './version.ts';

const ok = (cond: boolean, msg: string) => {
  if (!cond) throw new Error(msg);
};
ok(isNewer('0.10.0', '0.9.1'), '자리수로 비교 (문자열 비교면 틀림)');
ok(isNewer('1.0.0', '0.9.0'), '1.0.0 > 0.9.0');
ok(!isNewer('0.9.0', '0.9.0'), '같으면 새 버전 아님');
ok(!isNewer('0.9.0', '1.0.0'), '옛 버전');
ok(!isNewer('1.0', '1.0.0'), '빠진 자리는 0');
console.log('version ok');
