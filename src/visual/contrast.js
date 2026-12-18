async (samples, png) => {
  document.getElementById('beetle-hide-ink')?.remove();
  const bytes=Uint8Array.from(atob(png),c=>c.charCodeAt(0));
  const bitmap=await createImageBitmap(new Blob([bytes],{type:'image/png'}));
  const canvas=new OffscreenCanvas(bitmap.width,bitmap.height);
  const ctx=canvas.getContext('2d',{willReadFrequently:true});
  ctx.drawImage(bitmap,0,0);
  bitmap.close();
  const luminance=(rgb)=>rgb.reduce((n,c,i)=>{
    c/=255;
    return n+[.2126,.7152,.0722][i]*(c<=.04045?c/12.92:((c+.055)/1.055)**2.4);
  },0);
  const issues=[];
  for(const {x,y,width,height,color,selector,minimum} of samples){
    const rgba=color.match(/[\d.]+/g).map(Number);
    const alpha=rgba[3]??1;
    const ratios=[];
    for(let i=1;i<=9;i++) for(let j=2;j<=4;j++){
      const bg=[...ctx.getImageData(x+i*width/10,y+j*height/6,1,1).data].slice(0,3);
      const a=luminance(bg)+.05,b=luminance(bg.map((v,k)=>v*(1-alpha)+alpha*rgba[k]))+.05;
      ratios.push(Math.max(a,b)/Math.min(a,b));
    }
    const ratio=ratios.sort((a,b)=>a-b)[2];
    if(ratio<minimum) issues.push({rule:'foreground_contrast',selector,detail:'Sampled contrast '+ratio.toFixed(2)+' below '+minimum});
  }
  return JSON.stringify(issues);
}
