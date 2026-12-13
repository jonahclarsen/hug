import {period,seriesFor,paddedScale,dayX} from '/assets/progress-data.js';
const $=id=>document.getElementById(id);
const palette=['#16a34a','#2563eb','#d97706','#9333ea','#dc2626','#0891b2','#db2777','#64748b','#65a30d','#7c3aed'];
const charts=new Map();
let busy=false, timer, lastSignature='', displayed=false;
const range=()=>period(Number($('progress-range').value));
const dark=()=>document.documentElement.classList.contains('dark');
function options(id,series,axis,dates,unit) {
  return {
    series, chart:{id,type:'line',height:id==='lifting-chart'?340:280,fontFamily:'inherit',foreColor:dark()?'#d6d3d1':'#57534e',background:'transparent',toolbar:{show:false},zoom:{enabled:false},animations:{enabled:false}},
    theme:{mode:dark()?'dark':'light'}, colors:id==='calorie-chart'?['#d97706']:palette,
    stroke:{curve:'straight',width:2.5},markers:{size:3,hover:{sizeOffset:2}},dataLabels:{enabled:false},
    grid:{borderColor:dark()?'#44403c':'#e7e5e4',padding:{left:4,right:12}},
    xaxis:{type:'datetime',min:dayX(dates[0]),max:dayX(dates.at(-1)),labels:{datetimeUTC:true,format:'dd MMM',hideOverlappingLabels:true},tooltip:{enabled:false},axisBorder:{show:false},axisTicks:{show:false}},
    yaxis:{tickAmount:4,...axis,labels:{formatter:value=>unit==='lb'?value.toFixed(1):Number(value.toFixed(unit==='kg'?2:1)).toLocaleString()},title:{text:unit}},
    tooltip:{shared:false,intersect:false,x:{format:'dd MMM yyyy'},y:{formatter:value=>value==null?'No record':`${Number(value.toFixed(unit==='kg'?2:1)).toLocaleString()} ${unit}`}},
    legend:{show:id==='lifting-chart',showForSingleSeries:true,position:'bottom',fontSize:'12px',markers:{size:4},itemMargin:{horizontal:8,vertical:5}},
    noData:{text:id==='lifting-chart'?'No completed sets for this measure yet':'No records in this date range',style:{color:dark()?'#a8a29e':'#78716c'}},
  };
}
async function draw(id,config) {
  if (!charts.has(id)) { const chart=new window.zApexCharts($(id),config); charts.set(id,chart); await chart.render(); }
  else await charts.get(id).updateOptions(config,false,false);
}
async function render(data,dates) {
  const metric=$('lifting-metric').value, series=seriesFor(data,dates,metric);
  const weight=series.weight.filter(p=>p.y!==null), calories=series.calories.filter(p=>p.y!==null);
  const delta=weight.length>1?Math.round((weight.at(-1).y-weight[0].y)*10)/10:null;
  $('weight-summary').textContent=weight.length?`${weight.at(-1).y.toFixed(1)} lb`:'No weigh-ins';
  $('weight-detail').textContent=delta===null?'Latest weigh-in each day · lb':`${delta>0?'+':''}${delta.toFixed(1)} lb over ${weight.length} logged days`;
  $('calorie-summary').textContent=calories.length?`${Math.round(calories.reduce((n,p)=>n+p.y,0)/calories.length).toLocaleString()} kcal avg`:'No food logs';
  const unit=metric==='volume'?'kg·reps':'kg';
  $('lifting-detail').textContent=`${metric==='volume'?'Total volume each day':'Heaviest set each day'} · ${series.lifts.length} ${series.lifts.length===1?'exercise':'exercises'}`;
  $('lifting-chart').setAttribute('aria-label',`Lifting progress by exercise in ${unit}`);
  $('lifting-caption').textContent=(metric==='volume'?'Sum of weight × reps across all completed sets per exercise each day. More sets also increase volume; today’s total grows as you log sets.':'Heaviest weight in a completed set per exercise each day, regardless of reps.')+' Uses your logged weight per dumbbell. Planks and sets without added weight are excluded. Tap a legend item to hide or show an exercise.';
  const calorieOptions=options('calorie-chart',calories.length?[{name:'Calories',data:series.calories}]:[],{min:0,max:5000,tickAmount:10},dates,'kcal');
  await draw('weight-chart',options('weight-chart',weight.length?[{name:'Weight',data:series.weight}]:[],paddedScale(weight.map(p=>p.y),1),dates,'lb'));
  await draw('lifting-chart',options('lifting-chart',series.lifts.map(({name,data})=>({name,data})),paddedScale(series.lifts.flatMap(s=>s.data.map(p=>p.y)),1,true),dates,unit));
  await draw('calorie-chart',calorieOptions);
}
async function refresh() {
  if(busy || document.hidden) return;
  busy=true;
  const requested=$('progress-range').value, dates=range();
  try {
    if(!window.zApexCharts) throw new Error('Charts unavailable');
    const response=await fetch(`/api/progress?start=${dates.start}&end=${dates.end}`,{cache:'no-store',signal:AbortSignal.timeout(15000)});
    if(!response.ok) throw new Error('Progress unavailable');
    const data=await response.json();
    if(requested!==$('progress-range').value) return;
    const signature=JSON.stringify([data,dates.dates,$('lifting-metric').value,dark()]);
    if(signature!==lastSignature) { await render(data,dates.dates);lastSignature=signature; }
    displayed=true;
    $('progress-status').textContent='Up to date · refreshes automatically';
    $('progress-status').dataset.state='saved';
  } catch {
    $('progress-status').textContent=displayed?'Connection interrupted. Showing last saved progress; retrying automatically.':'Could not load progress. Retrying automatically.';
    $('progress-status').dataset.state='error';
  } finally {
    busy=false; clearTimeout(timer);
    timer=setTimeout(refresh,requested!==$('progress-range').value?0:5000);
  }
}
$('lifting-metric').onchange=()=>{lastSignature='';void refresh();};
$('progress-range').onchange=()=>{lastSignature='';void refresh();};
document.addEventListener('visibilitychange',()=>{clearTimeout(timer);if(!document.hidden)void refresh();});
window.addEventListener('focus',()=>void refresh());
window.addEventListener('online',()=>void refresh());
new MutationObserver(()=>{lastSignature='';void refresh();}).observe(document.documentElement,{attributes:true,attributeFilter:['class']});
void refresh();
