import {readFileSync} from 'node:fs';
import {stripTypeScriptTypes} from 'node:module';
import vm from 'node:vm';
const root=process.cwd()+'/weather-renderer/gui/';
const H=await import(root+'src/history.ts');
const D=await import(root+'src/date.ts');
const A=await import(root+'src/air.ts');
const W=await import(root+'src/assets.ts');
const now='2025-12-31T16:30:00.000Z';
const samples=[];
function encode(v){
 if(v===undefined)return {$type:'undefined'};
 if(typeof v==='number'&&!Number.isFinite(v))return {$type:'number',value:String(v)};
 if(Object.is(v,-0))return {$type:'number',value:'-0'};
 if(v instanceof Date)return Number.isNaN(v.getTime())?{$type:'Date',value:'Invalid Date'}:{$type:'Date',iso:v.toISOString()};
 if(Array.isArray(v))return v.map(encode);
 if(v&&typeof v==='object')return Object.fromEntries(Object.entries(v).map(([k,x])=>[k,encode(x)]));
 return v;
}
function add(id,name,fn,args,extra={}){samples.push({id,function:name,input:encode(args),output:encode(fn(...args)),...extra});}
const row=(time,temperature)=>({time,temperature});
const newest=Date.UTC(2026,6,20,10);
const hourly=Array.from({length:24},(_,i)=>{const t=new Date(newest-i*3600000).toISOString();return row(t.slice(0,10)+' '+t.slice(11,16),i)});
add('history-existing-window','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[hourly,18]);
add('history-existing-ascending','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[hourly.slice(0,4).reverse(),3]);
add('history-existing-legacy','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[[row('10:00',10),row('09:00',9),row('08:00',8),row('07:00',7)],3]);
add('history-existing-nonfinite','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[[row('2026-07-20 10:00',NaN),{time:'2026-07-20 09:00'},row('2026-07-20 08:00',28)]]);
add('history-stable','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[[{...row('2026-07-20 10:00',21),humidity:50},{...row('2026-07-20 09:00',20),pressure:1000},{...row('2026-07-20 10:00',22),rain_1h:null}],3]);
add('history-one-invalid-whole-fallback','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[[row('2026-07-20 08:00',8),row('2026-02-30 09:00',9),row('2026-07-20 10:00',10)],2]);
add('history-filter-before-date-validation','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[[row('bad',Infinity),row('2026-07-20 10:00',10),row('2026-07-20 08:00',8)]]);
for(const limit of [0,-1,1,1.9])add('history-limit-'+limit,'recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[hourly.slice(0,3),limit]);
add('history-null-and-inf','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[[row(null,10),row('x',null),row('y',-Infinity),row('z',-3)]]);
add('history-timestamp-suffix','recentTemperatureHistoryRows',H.recentTemperatureHistoryRows,[[row('2026-7-20T9:00:05+08:00',1),row('2026-7-20 9:00:04Z',2)]]);
for(const n of [18,8,2,0,1,9])add('ticks-'+n,'temperatureHistoryTickIndices',H.temperatureHistoryTickIndices,[n]);
add('sg-existing-real-preservation','savitzkyGolayTemperaturePlotSamples',H.savitzkyGolayTemperaturePlotSamples,[[20,21,24,29,36],2]);
add('sg-existing-curved-midpoint','savitzkyGolayTemperaturePlotSamples',H.savitzkyGolayTemperaturePlotSamples,[[0,1,4,9,16],1],{existingAssertion:{position:1.5,temperature:2.275,matcher:'toBeCloseTo',digits:6}});
add('sg-existing-global-clamp','savitzkyGolayTemperaturePlotSamples',H.savitzkyGolayTemperaturePlotSamples,[[10,30,11,29,12]]);
for(const [id,args]of [['empty',[[]]],['single',[[-3]]],['two',[[0,10],1]],['four',[[-2,0,4,1],1]],['clamped-plateau',[[0,0,10,10,10],2]],['floor',[[0,1],1.9]],['negative-count',[[0,1],-1]],['nan',[[0,NaN],1]]])add('sg-'+id,'savitzkyGolayTemperaturePlotSamples',H.savitzkyGolayTemperaturePlotSamples,args);
const dateCases=[['empty',null],['undefined',undefined],['blank','  '],['invalid','  nonsense  '],['invalid-day','2026-02-29'],['leap','2024年2月29日'],['local-today','2026-01-01'],['yesterday','2025-12-31'],['tomorrow','2026-01-02'],['weekday-start','2026-01-03'],['weekday-end','2026-01-08'],['specific-plus-eight','2026-01-09'],['nearest-previous','12-31'],['nearest-next','01/02'],['partial-leap','02-29'],['year-0099','0099-01-01'],['trailing-zone','2026-01-01T1:02:03+08:00'],['invalid-time-not-validated','2026-01-01 99:99:99'],['mixed-separator','2026/1.1'],['invalid-boundary','2026-01-01garbage']];
for(const [id,value]of dateCases){const output={};for(const name of ['multiDayDateLabel','multiDayDateTimeLabel','calendarDateIso'])output[name]=D[name](value,new Date(now));samples.push({id:'date-'+id,function:['multiDayDateLabel','multiDayDateTimeLabel','calendarDateIso'],input:encode([value,{$type:'Date',iso:now}]),output});}
const tie='2023-12-31T16:30:00.000Z';
for(const name of ['multiDayDateLabel','multiDayDateTimeLabel','calendarDateIso'])add('date-nearest-year-tie-'+name,name,D[name],['07-02',new Date(tie)]);
add('date-invalid-now','calendarDateIso',D.calendarDateIso,['01-01',new Date(NaN)]);
add('air-existing-slots','pollutantReadings',A.pollutantReadings,[{aqi:46,pm2_5:18,co:0.7,no2:null}]);
add('air-existing-no-invention','pollutantReadings',A.pollutantReadings,[{aqi:46,category:'优'}]);
add('air-existing-nonfinite','pollutantReadings',A.pollutantReadings,[{pm10:NaN,o3:Infinity}]);
add('air-null','pollutantReadings',A.pollutantReadings,[null]);
add('air-preserve-negative-zero','pollutantReadings',A.pollutantReadings,[{pm2_5:-1,pm10:0,no2:1,so2:2,co:0.7,o3:3}]);
// Only extract this previously inspected pure function; never import main.ts.
const main=readFileSync(root+'src/main.ts','utf8');
const match=main.match(/^function aqiLevel\(aqi\?: number \| null\): string \{\n(?:[^\n]*\n)*?\}/m);
if(!match)throw Error('aqiLevel exact source not found');
const aqiLevel=vm.runInNewContext('('+stripTypeScriptTypes(match[0])+')');
for(const x of [undefined,null,-Infinity,-1,0,50,50.1,100,100.1,Infinity,NaN])add('aqi-'+String(x),'aqiLevel (private source extraction)',aqiLevel,[x]);
for(const x of ['晴','Partly cloudy','小雨','Thunderstorm','雨夹雪','轻雾','雷阵雨',null,'—','雷雪雨雾云晴','冰雹 rain','沙尘晴','DRIZZLE','clearly'])add('atmosphere-'+String(x),'weatherAtmosphere',W.weatherAtmosphere,[x]);
for(const [id,args]of [['first-usable',[undefined,null,' ','-','--','—','  雨夹雪  ','晴']],['none',[null,'-','--','—','']],['not-special',['---','晴']]])add('description-'+id,'usableWeatherDescription',W.usableWeatherDescription,args);
for(const x of ['晴','云','雨','雷','雪','雾',null])add('asset-'+String(x),'weatherAsset',W.weatherAsset,[x],{comparison:'Exact output is Node file URL; for Rust compare classification-to-relative-SVG mapping, not checkout-specific absolute prefix.'});
const result={schemaVersion:1,runtime:process.version,TZ:process.env.TZ,resolvedTimezone:Intl.DateTimeFormat().resolvedOptions().timeZone,defaultNow:now,localNow:new Date(now).toString(),specialValueEncoding:'Objects with $type preserve undefined, nonfinite numbers and Date inputs; missing object keys stay missing. Function-array cases apply the same arguments to each listed function.',sampleCount:samples.length,samples};
console.log(JSON.stringify(result,null,2));
