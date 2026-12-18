async (selectors, toggle, dark) => {
  const button=document.querySelector(toggle);
  if(dark && button?.tagName==='BUTTON' && !button.form) button.click();
  await new Promise(r=>setTimeout(r,180));
  const samples=[];
  for(const selector of selectors) for(const el of document.querySelectorAll(selector)) {
    const {x,y,width,height}=el.getBoundingClientRect();
    if(width<1 || height<1 || y<0 || y+height>innerHeight) continue;
    const s=getComputedStyle(el);
    const size=parseFloat(s.fontSize);
    samples.push({selector,x,y,width,height,color:s.color,minimum:size>=24 || (size>=18.66 && parseInt(s.fontWeight)>=700)?3:4.5});
  }
  if(samples.length) {
    const style=document.createElement('style');
    style.id='beetle-hide-ink';
    style.textContent=selectors.join(',')+'{-webkit-text-fill-color:transparent!important;text-shadow:none!important}';
    document.head.append(style);
  }
  return JSON.stringify(samples);
}
