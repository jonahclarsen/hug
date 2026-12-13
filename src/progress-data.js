const rounded = (n) => Math.round(n * 10) / 10;
export const dayKey = (timestamp) => {
  const d = new Date(timestamp);
  return `${d.getFullYear()}-${String(d.getMonth()+1).padStart(2,'0')}-${String(d.getDate()).padStart(2,'0')}`;
};
// Plot calendar dates in UTC to avoid DST distorting the spacing between daily buckets.
export const dayX = (key) => Date.parse(`${key}T00:00:00Z`);
export function period(days, now = new Date()) {
  const end = new Date(now); end.setHours(0,0,0,0); end.setDate(end.getDate()+1);
  const start = new Date(end); start.setDate(start.getDate()-days);
  const dates=[];
  for (const d=new Date(start); d<end; d.setDate(d.getDate()+1)) dates.push(dayKey(d));
  return {start:+start,end:+end,dates};
}
export function paddedScale(values, minimumPadding = 1, zero = false) {
  const present=values.filter(Number.isFinite);
  if (!present.length) return {min:0,max:10};
  const lo=Math.min(...present), hi=Math.max(...present), pad=Math.max(minimumPadding,(hi-lo)*.15);
  const stepMagnitude=10**Math.floor(Math.log10((hi+pad)/4));
  const ceiling=zero?Math.ceil((hi+pad)/4/stepMagnitude)*stepMagnitude*4:Math.ceil((hi+pad)*10)/10;
  return {min:zero?0:Math.max(0,Math.floor((lo-pad)*10)/10),max:ceiling};
}
export function seriesFor(data, dates, metric='volume') {
  const allowed = new Set(dates), weights=new Map(), calories=new Map(), exercises=new Map();
  for (const row of data.weights) {
    const key=dayKey(row.timestamp);
    if (allowed.has(key) && (!weights.has(key) || row.timestamp>=weights.get(key).timestamp)) weights.set(key,row);
  }
  for (const row of data.calories) {
    const key=dayKey(row.timestamp);
    if (allowed.has(key)) calories.set(key,(calories.get(key)||0)+row.kcal);
  }
  for (const row of data.lifts) {
    const key=dayKey(row.timestamp);
    if (!allowed.has(key) || !Number.isFinite(row.volume) || row.volume<=0) continue;
    if (!exercises.has(row.exercise)) exercises.set(row.exercise,{name:row.name,days:new Map()});
    const points=exercises.get(row.exercise).days, value=metric==='load'?row.load:row.volume;
    points.set(key,metric==='load'?Math.max(points.get(key)??0,value):(points.get(key)??0)+value);
  }
  return {
    weight: dates.map(key=>({x:dayX(key),y:weights.has(key)?rounded(weights.get(key).grams/453.59237):null})),
    calories: dates.map(key=>({x:dayX(key),y:calories.has(key)?rounded(calories.get(key)):null})),
    lifts: [...exercises.entries()].sort(([a],[b])=>a.localeCompare(b)).map(([id,e])=>({id,name:e.name,data:[...e.days].sort(([a],[b])=>a.localeCompare(b)).map(([day,value])=>({x:dayX(day),y:metric==='load'?value:rounded(value)}))})),
  };
}
