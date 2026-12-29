/* docs.rokha.ai: a Copy button on everything meant to be pasted.
   - every <pre> block
   - every <code> inside .line (one command a row)
   - every <code> inside .cp (a literal in a sentence)
   Pages read the same without this file. */
(function () {
  function write(text) {
    if (navigator.clipboard && window.isSecureContext) return navigator.clipboard.writeText(text);
    return new Promise(function (ok, no) {
      var t = document.createElement('textarea');
      t.value = text; t.setAttribute('readonly', '');
      t.style.position = 'fixed'; t.style.opacity = '0';
      document.body.appendChild(t); t.select();
      try { document.execCommand('copy') ? ok() : no(); } catch (e) { no(e); }
      document.body.removeChild(t);
    });
  }
  function button(source, what) {
    var b = document.createElement('button');
    b.type = 'button'; b.className = 'copy'; b.textContent = 'Copy';
    b.setAttribute('aria-label', 'Copy ' + what);
    b.addEventListener('click', function () {
      write(source.textContent.replace(/\s+$/, '')).then(function () {
        b.textContent = 'Copied'; b.classList.add('done');
      }, function () { b.textContent = 'Select it'; });
      setTimeout(function () { b.textContent = 'Copy'; b.classList.remove('done'); }, 1600);
    });
    return b;
  }
  function mount() {
    var pres = document.querySelectorAll('main pre');
    for (var i = 0; i < pres.length; i++) {
      var pre = pres[i];
      if (pre.parentNode.classList.contains('code')) continue;
      var box = document.createElement('div');
      box.className = 'code';
      pre.parentNode.insertBefore(box, pre);
      box.appendChild(pre);
      box.appendChild(button(pre, 'this block'));
    }
    var codes = document.querySelectorAll('.line > code, .cp > code');
    for (var j = 0; j < codes.length; j++) {
      var c = codes[j];
      if (c.nextElementSibling && c.nextElementSibling.classList.contains('copy')) continue;
      c.parentNode.appendChild(button(c, c.textContent.length > 60 ? 'this command' : c.textContent));
    }
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount);
  else mount();
})();
