const foreground='a[href],button,input,select,textarea,label,summary,form,fieldset,table,img,svg,canvas,video,iframe,object,embed,[tabindex],[role="button"],[role="link"],[role="dialog"],[role="toolbar"],[contenteditable]:not([contenteditable="false"])';

function transparent(color:string){
  return color==='transparent'||/^(?:rgba\([^,]+,[^,]+,[^,]+,\s*0\s*\)|.*\/\s*0(?:%)?\s*\))$/.test(color);
}

function contains(rect:DOMRect,x:number,y:number){
  return x>=rect.left&&x<rect.right&&y>=rect.top&&y<rect.bottom;
}

function paintsAt(element:Element,x:number,y:number){
  const style=getComputedStyle(element);
  if(!transparent(style.backgroundColor)||style.backgroundImage!=='none'||style.backdropFilter!=='none')return true;
  const rect=element.getBoundingClientRect();
  if(contains(rect,x,y)&&(
    (!transparent(style.borderTopColor)&&y-rect.top<parseFloat(style.borderTopWidth))||
    (!transparent(style.borderRightColor)&&rect.right-x<=parseFloat(style.borderRightWidth))||
    (!transparent(style.borderBottomColor)&&rect.bottom-y<=parseFloat(style.borderBottomWidth))||
    (!transparent(style.borderLeftColor)&&x-rect.left<parseFloat(style.borderLeftWidth))
  ))return true;
  // Measure the text itself, not the full width of a stretched heading or label row.
  for(const node of element.childNodes){
    if(node.nodeType!==Node.TEXT_NODE||!node.textContent?.trim())continue;
    const range=document.createRange();
    range.selectNodeContents(node);
    if(Array.from(range.getClientRects()).some(box=>contains(box,x,y)))return true;
  }
  return false;
}

export function hitsGlobe(globe:HTMLElement,workspace:HTMLElement,x:number,y:number){
  const b=globe.getBoundingClientRect();
  if(!b.width||!b.height||Math.hypot((x-b.left)/b.width-.5,(y-b.top)/b.height-.5)>.5)return false;
  // CSS supplies the stacking order. Transparent layout boxes can pass a click to
  // the globe, but a filled panel still owns its padding, even with a translucent fill.
  const checked=new Set<Element>();
  for(const hit of document.elementsFromPoint(x,y)){
    if(globe.contains(hit))return true;
    if(!workspace.contains(hit))return false;
    for(let element:Element|null=hit;element&&element!==workspace;element=element.parentElement){
      if(checked.has(element))break;
      checked.add(element);
      if(element.matches(foreground)||paintsAt(element,x,y))return false;
    }
  }
  return false;
}
