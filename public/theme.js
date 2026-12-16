// Apply the stored or system theme before the first paint.
(function () {
  var KEY = 'lingolevel_theme';
  var media = window.matchMedia('(prefers-color-scheme: dark)');
  var stored = null;
  try {
    stored = window.localStorage.getItem(KEY);
  } catch (e) { stored = null; }
  var explicit = stored === 'light' || stored === 'dark' ? stored : null;
  function apply(theme) {
    document.documentElement.classList.toggle('dark', theme === 'dark');
  }
  apply(explicit || (media.matches ? 'dark' : 'light'));
  window.__theme = {
    get: function () { return explicit || (media.matches ? 'dark' : 'light'); },
    set: function (theme) {
      explicit = theme;
      try { window.localStorage.setItem(KEY, theme); } catch (e) {}
      apply(theme);
    },
    subscribe: function (listener) {
      function handler(e) {
        if (explicit) return;
        var next = e.matches ? 'dark' : 'light';
        apply(next);
        listener(next);
      }
      media.addEventListener('change', handler);
      return function () {
        media.removeEventListener('change', handler);
      };
    },
  };
})();
