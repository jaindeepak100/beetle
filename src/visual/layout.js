// Evaluated only on opt-in local builds. Do not navigate or submit forms.
async (profile, reference) => {
  const issues = [];
  const flag = (rule, selector, detail) => issues.push({rule, selector, detail});
  const query = s => document.querySelector(s);
  const rect = el => el.getBoundingClientRect();
  const wait = () => new Promise(resolve => setTimeout(resolve, 90));
  const header = query(profile.header);
  const height = header ? Math.round(rect(header).height) : 0;
  if (!height || (reference && Math.abs(height-reference)>1))
    flag('header_geometry_drift', profile.header, 'Height '+height+'px, reference '+reference+'px');
  const links = [...document.querySelectorAll(profile.links)];
  if (!links.length || links.some(a => !rect(a).width || Math.abs(rect(a).top-rect(links[0]).top)>2))
    flag('navigation_wrapped', profile.links, 'Expected one visible navigation row');
  const start = scrollY;
  window.scrollTo({top:600,behavior:'instant'});
  await wait();
  if (header && scrollY>20 && Math.abs(rect(header).top)>2)
    flag('sticky_header_lost', profile.header, 'Header top after scrolling: '+rect(header).top);
  window.scrollTo({top:start,behavior:'instant'});
  const theme = () => document.documentElement.getAttribute(profile.themeAttribute);
  const before = theme();
  const btn = query(profile.toggle);
  if (!btn || btn.tagName!=='BUTTON' || btn.form)
    flag('theme_transition_failed',profile.toggle,'Missing standalone theme button');
  for(let pass=0;pass<2;pass++) {
    if (pass && btn && btn.tagName==='BUTTON' && !btn.form) {
      btn.click();
      await wait();
      if (!theme() || before===theme()) flag('theme_transition_failed',profile.toggle,'Theme did not change');
    }
    for(const sel of profile.fit || []) {
      for(const el of document.querySelectorAll(sel)) {
        if(!rect(el).width) continue;
        const box=rect(el), parent=rect(el.parentElement);
        if(box.width>parent.width+1 || box.right>innerWidth+1 || box.left< -1 || el.scrollWidth>el.clientWidth+2)
          flag('component_clipped',sel,'Check component width at '+theme()+' theme');
      }
    }
    if(pass && btn && btn.tagName==='BUTTON' && !btn.form) {
      btn.click();
      await wait();
      if(theme()!==before) flag('theme_transition_failed',profile.toggle,'Theme did not restore');
    }
  }
  return JSON.stringify({height,issues,hasContrast:(profile.contrast || []).some(s => query(s))});
}
