const pairs = [['rose','amber'], ['amber','mint'], ['rose','mint']] as const;

// Mix the calendar day into a repeatable palette choice without storing UI preferences per day.
function mix(day: number) {
  let n = (day + 0x9e3779b9) | 0;
  n = Math.imul(n ^ (n >>> 16), 0x85ebca6b);
  n = Math.imul(n ^ (n >>> 13), 0xc2b2ae35);
  return (n ^ (n >>> 16)) >>> 0;
}

export function notePalette(date: string) {
  const day = Math.floor(Date.parse(date + 'T00:00:00Z') / 86_400_000);
  const pick = (n: number) => mix(n) % pairs.length;
  // Choose even days independently. Odd days avoid the combinations on both sides.
  const available = day % 2 === 0 ? [pick(day)] : [0,1,2].filter(i => i !== pick(day - 1) && i !== pick(day + 1));
  const pair = pairs[available[mix(day) % available.length]] ?? pairs[0];
  return mix(day + 131) % 2 ? {company:pair[1],home:pair[0]} : {company:pair[0],home:pair[1]};
}
