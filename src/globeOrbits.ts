// Match the backdrop globe's placement in the 425 × 225 view box.
const cx=292, cy=113, focal=510, radians=Math.PI/180;
const point=(radius:number, tilt:number, roll:number, t:number)=>{
  const screenRoll=roll*radians, inclination=tilt*radians;
  const x=radius*Math.cos(t), y=radius*Math.sin(t)*Math.cos(inclination);
  const z=radius*Math.sin(t)*Math.sin(inclination), k=focal/(focal-z);
  return [cx+k*(x*Math.cos(screenRoll)-y*Math.sin(screenRoll)),
          cy+k*(x*Math.sin(screenRoll)+y*Math.cos(screenRoll))] as const;
};

export function orbitPath(radius:number,tilt:number,roll:number){
  const points=Array.from({length:97},(_,i)=>point(radius,tilt,roll,i*Math.PI/48));
  const path=(from:number,to:number)=>points.slice(from,to+1).map(([x,y],i)=>(i?'L':'M')+x.toFixed(2)+' '+y.toFixed(2)).join(' ');
  const length=points.slice(1,49).reduce((total,[x,y],i)=>total+Math.hypot(x-points[i][0],y-points[i][1]),0);
  return {near:path(0,48),far:path(48,96),phase:-length};
}

export function orbitAircraft(radius:number,tilt:number,roll:number,t:number){
  const [x,y]=point(radius,tilt,roll,t),[a,b]=point(radius,tilt,roll,t-.01);
  const rotation=Math.atan2(y-b,x-a)/radians+90;
  return 'translate('+x.toFixed(2)+' '+y.toFixed(2)+') rotate('+rotation.toFixed(2)+') scale(.69)';
}
