// Supplemental legacy observations, generated only from the fixed-baseline TS.
// Run with TZ=Asia/Shanghai NODE_DISABLE_COMPILE_CACHE=1 node THIS_FILE.
const root = new URL('../../../../weather-renderer/gui/src/', import.meta.url);
const H = await import(new URL('history.ts', root));
const D = await import(new URL('date.ts', root));
const A = await import(new URL('air.ts', root));
const W = await import(new URL('assets.ts', root));
function encode(value) {
  if (value === undefined) return {$type:'undefined'};
  if (typeof value === 'number' && !Number.isFinite(value)) return {$type:'number',value:String(value)};
  if (Object.is(value,-0)) return {$type:'number',value:'-0'};
  if (Array.isArray(value)) return value.map(encode);
  if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([key,v])=>[key,encode(v)]));
  return value;
}
const samples = [];
function add(id, name, fn, args) { samples.push({id,function:name,input:encode(args),output:encode(fn(...args))}); }
const now = '2025-12-31T16:30:00.000Z';
for (const [index, value] of [
  '\ufeff2026-01-01\ufeff', '2026-01-01\u0085', '2026-01-01 9:00:0',
  '2026-01-01\u00a09:00:03', '2026-01-01 1:234:56', '2026-01-01 001:00',
  '2026-01-01T9:00:001', '2026-01-01日T9:00', '2026-01-01日x',
  '0100-01-01', '0000-01-01', '1900-02-29', '2000-02-29', '9999-12-31',
  '2026-13-01', '2026-00-01', '2026-01-00', '2026-1-123',
  '2026-01-01\u2028text 1:23', '2026-01-01  text T23:59:59+09:00',
  '１月１日', '1月1日', '1.1', '12/31T23:59',
].entries()) {
  const output = {};
  for (const name of ['multiDayDateLabel','multiDayDateTimeLabel','calendarDateIso']) output[name]=D[name](value,new Date(now));
  samples.push({id:'date-boundary-'+index,function:Object.keys(output),input:[value,{$type:'Date',iso:now}],output});
}
const valid = [{time:'2026-01-01 01:00',temperature:1},{time:'2026-01-01 00:00',temperature:2}];
const legacy = [{...valid[0],time:'legacy'},valid[1]];
for (const [kind, rows] of [['valid',valid],['fallback',legacy]]) {
  for (const value of [0.5,NaN,Infinity,-Infinity]) add('history-'+kind+'-'+String(value),'recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[rows,value]);
}
for (const [index,time] of [
  '0099-01-01 01:00', '0100-01-01 01:00', '2026-01-01 24:00',
  '2026-01-01T9:00:0', '2026-01-01T9:00:601', '2026-01-01T9:00:001',
  '2026-01-01\ufeff9:00', '2026-01-01\u00859:00', '2026-1-123 9:00',
].entries()) add('history-time-boundary-'+index,'recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[[{time,temperature:3,metadata:{preserved:true}},valid[0]],1]);
for (const value of [NaN,0.5,1.9,Infinity]) add('tick-boundary-'+String(value),'temperatureHistoryTickIndices',H.temperatureHistoryTickIndices,[value]);
for (const [index,args] of [
  [[0,1],NaN], [[0,1],-Infinity], [[],Infinity], [[1],Infinity],
  [[-0,-0],1], [[Infinity,1],1], [[1,Infinity],1], [[-Infinity,1],1],
].entries()) add('sg-boundary-'+index,'savitzkyGolayTemperaturePlotSamples',H.savitzkyGolayTemperaturePlotSamples,args);
add('air-signed-zero','pollutantReadings',A.pollutantReadings,[{pm2_5:-0,co:-0}]);
add('air-undefined','pollutantReadings',A.pollutantReadings,[undefined]);
add('description-bom','usableWeatherDescription',W.usableWeatherDescription,['\ufeff晴\ufeff']);
add('description-u0085','usableWeatherDescription',W.usableWeatherDescription,['\u0085']);
const callCount=samples.reduce((n,s)=>n+(Array.isArray(s.function)?s.function.length:1),0);
console.log(JSON.stringify({schemaVersion:1,runtime:process.version,TZ:process.env.TZ,defaultNow:now,sampleCount:samples.length,callCount,specialValueEncoding:'Same $type tags as typescript-goldens.json; explicit local clock mapping required.',samples},null,2));
