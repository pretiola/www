(() => {
  const container = document.getElementById('part-two-video');
  if (!container) return;

  const prompt = document.createElement('div');
  prompt.className = 'faith-video-prompt';
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'button';
  button.textContent = 'Load Part 2 video';
  button.setAttribute('aria-describedby', 'video-privacy-note');
  const note = document.createElement('p');
  note.id = 'video-privacy-note';
  note.textContent = 'Loading the video connects to YouTube.';
  prompt.append(button, note);

  button.addEventListener('click', () => {
    const player = document.createElement('iframe');
    player.src = 'https://www.youtube-nocookie.com/embed/LnLBxuHEbhM';
    player.title = 'The Artificial Intelligence Revolution: Part 2 — lecture recording';
    player.width = '800';
    player.height = '450';
    player.allow = 'encrypted-media; picture-in-picture; web-share';
    player.allowFullscreen = true;
    player.referrerPolicy = 'strict-origin-when-cross-origin';
    container.replaceChildren(player);
    player.focus();
  }, { once: true });

  container.append(prompt);
  container.hidden = false;
})();
