// Keep the iframe visual-only: all scrolling and focus stay in the parent page.
const painting = document.getElementById('mhri-artwork');
if (painting) {
  const frame = document.createElement('iframe');
  const header = document.querySelector('.site-header');
  frame.title = 'The Good Shepherd — animated MHRI painting';
  frame.src = '/static/mhri/index.html?v=20260920-scroll-clouds';
  frame.tabIndex = -1;
  frame.setAttribute('inert', '');
  const mouseInteraction = window.matchMedia('(min-width: 801px) and (hover: hover) and (pointer: fine)');
  const sendHover = (active, x = 0, y = 0) => {
    frame.contentWindow?.postMessage({type: 'pretiola-art-hover', active, x, y}, window.location.origin);
  };
  painting.addEventListener('pointermove', event => {
    if (!mouseInteraction.matches || event.pointerType !== 'mouse' || event.buttons !== 0) return;
    const rect = painting.getBoundingClientRect();
    sendHover(true, (event.clientX - rect.left) / rect.width * 2 - 1,
      (event.clientY - rect.top) / rect.height * 2 - 1);
  }, {passive: true});
  painting.addEventListener('pointerleave', () => sendHover(false), {passive: true});
  painting.addEventListener('pointerdown', () => sendHover(false), {passive: true});
  mouseInteraction.addEventListener('change', () => sendHover(false));
  let scrollFrame = 0;
  let lastState;
  const updateScroll = () => {
    scrollFrame = 0;
    const rect = painting.getBoundingClientRect();
    const covered = header && getComputedStyle(header).position === 'sticky' ? header.offsetHeight : 0;
    const visible = !document.hidden && rect.bottom > covered && rect.top < window.innerHeight;
    const mobile = !mouseInteraction.matches;
    let progress = null;
    if (mobile && visible) {
      // A painting already in view at the top of the page starts at zero.
      // Finish as its bottom edge disappears behind the sticky header.
      const y = window.scrollY;
      const start = Math.max(0, y + rect.top - window.innerHeight);
      const end = y + rect.bottom - covered;
      progress = Math.max(0, Math.min(1, (y - start) / Math.max(1, end - start)));
    }
    if (lastState?.mobile === mobile && lastState.visible === visible && lastState.progress === progress) return;
    lastState = {type: 'pretiola-art-scroll', mobile, visible, progress};
    frame.contentWindow?.postMessage(lastState, window.location.origin);
  };
  const scheduleScroll = () => {
    if (!scrollFrame) scrollFrame = requestAnimationFrame(updateScroll);
  };
  window.addEventListener('scroll', scheduleScroll, {passive: true});
  window.addEventListener('resize', scheduleScroll, {passive: true});
  document.addEventListener('visibilitychange', scheduleScroll);
  mouseInteraction.addEventListener('change', scheduleScroll);
  const observer = new IntersectionObserver(scheduleScroll);
  observer.observe(painting);
  window.addEventListener('message', event => {
    if (event.source === frame.contentWindow && event.origin === window.location.origin
      && event.data?.type === 'pretiola-art-ready') {
      lastState = undefined;
      scheduleScroll();
    }
  });
  frame.addEventListener('load', () => { lastState = undefined; scheduleScroll(); });
  painting.replaceChildren(frame);
  scheduleScroll();
}
