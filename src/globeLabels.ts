export type MapCountry={code:string;name:string;polygons:number[][][];anchors:number[][]};
export type GlobeAtlas={lines:number[][];countries:MapCountry[]};
type Vector=[number,number,number];
type Ring={points:Float64Array;minX:number;maxX:number;minY:number;maxY:number};
type Country={code:string;name:string;rings:Ring[][];anchors:Vector[]};
export type MapLabel={name:string;x:number;y:number;active:boolean};
const rad=Math.PI/180;

export function globeVector(lon:number,lat:number):Vector{
  const p=lat*rad,l=lon*rad,c=Math.cos(p);
  return [c*Math.sin(l),Math.sin(p),c*Math.cos(l)];
}

export function prepareCountryLookup({lines,countries}:GlobeAtlas):Country[]{
  return countries.map(({polygons,anchors,...country})=>({...country,anchors:anchors.map(([lon,lat])=>globeVector(lon,lat)),rings:polygons.map(polygon=>polygon.map(indices=>{
    const points:number[]=[];
    let minX=180,maxX=-180,minY=90,maxY=-90;
    const add=(x:number,y:number)=>{points.push(x,y);minX=Math.min(minX,x);maxX=Math.max(maxX,x);minY=Math.min(minY,y);maxY=Math.max(maxY,y)};
    for(const index of indices){
      const arc=lines[index<0?~index:index];
      if(index<0)for(let i=arc.length-2;i>0;i-=2)add(arc[i],arc[i+1]);
      else for(let i=0;i<arc.length-2;i+=2)add(arc[i],arc[i+1]);
    }
    return {points:new Float64Array(points),minX,maxX,minY,maxY};
  }))}));
}

function includes({points,minX,maxX,minY,maxY}:Ring,x:number,y:number){
  if(x<minX||x>maxX||y<minY||y>maxY)return false;
  let inside=false;
  for(let i=0,j=points.length-2;i<points.length;j=i,i+=2){
    const a=points[i],b=points[i+1],c=points[j],d=points[j+1];
    if((b>y)!==(d>y)&&x<a+(y-b)*(c-a)/(d-b))inside=!inside;
  }
  return inside;
}

export function labelsAt(countries:Country[],x:number,y:number,size:number,lon:number,lat:number,display:Intl.DisplayNames,zoom=1,top=0,bottom=size){
  const center=size/2,r=center*zoom;
  const u=(x-center)/r,v=(center-y)/r,d2=1-u*u-v*v;
  if(d2<=0)return [];
  const cl=Math.cos(lon),sl=Math.sin(lon),cp=Math.cos(lat),sp=Math.sin(lat),d=Math.sqrt(d2);
  const py=v*cp+d*sp,pz=d*cp-v*sp;
  const point:Vector=[u*cl+pz*sl,py,pz*cl-u*sl];
  const longitude=Math.atan2(point[0],point[2])/rad,latitude=Math.asin(Math.max(-1,Math.min(1,py)))/rad;
  const hit=countries.find(c=>c.rings.some(([outer,...holes])=>includes(outer,longitude,latitude)&&!holes.some(h=>includes(h,longitude,latitude))));
  if(!hit)return [];
  const nameOf=(c:Country)=>c.code?display.of(c.code)||c.name:c.name;
  const widthOf=(name:string)=>Math.max(45,Math.min(186,Array.from(name).reduce((n,c)=>n+(c.charCodeAt(0)>255?12:7),18)));
  const clamp=(value:number,low:number,high:number)=>Math.max(low,Math.min(high,value));
  const project=([a,b,c]:Vector)=>{
    const z=c*cl+a*sl;
    return [center+(a*cl-c*sl)*r,center-(b*cp-z*sp)*r,z*cp+b*sp];
  };
  const selected=nameOf(hit);
  const markers=[{name:selected,x:clamp(x,widthOf(selected)/2,size-widthOf(selected)/2),y:clamp(y>bottom-32?y-20:y+17,top+12,bottom-12),active:true}];
  const neighbors=countries.filter(c=>c!==hit).flatMap(c=>{
    const options=c.anchors.map(a=>({p:project(a),score:a[0]*point[0]+a[1]*point[1]+a[2]*point[2]})).filter(({p:[ax,ay,depth],score})=>depth>.14&&score>.82&&Math.hypot(ax-center,ay-center)<center);
    options.sort((a,b)=>b.score-a.score);
    return options.length?[{country:c,...options[0]}]:[];
  }).sort((a,b)=>b.score-a.score);
  for(const {country,p:[ax,ay]} of neighbors){
    const name=nameOf(country),w=widthOf(name);
    if(ax<w/2||ax>size-w/2||ay<top+12||ay>bottom-12||markers.some(a=>Math.abs(a.y-ay)<25&&Math.abs(a.x-ax)<(widthOf(a.name)+w)/2+7))continue;
    markers.push({name,x:ax,y:ay,active:false});
    if(markers.length===5)break;
  }
  return markers.map(({name,x,y,active}):MapLabel=>({name,x:x/size*100,y:y/size*100,active}));
}
