'use strict';

var form = document.getElementById('nav-form');
var input = document.getElementById('address');
var navButtons = document.querySelectorAll('[data-nav]');

var warnedNoTauri = false;
var errorTimer = null;

function isLocalAppUrl(u){ return typeof u==='string' && (u.indexOf('tauri.localhost')!==-1 || u.indexOf('tauri://')===0); }

function displayUrl(u){ return isLocalAppUrl(u) ? '' : u; }

function warnNoTauriOnce() {
  if (warnedNoTauri) {
    return;
  }
  warnedNoTauri = true;
  console.warn('[toolbar] window.__TAURI__ is undefined; toolbar controls are no-ops in plain-browser preview.');
}

function getInvoke() {
  if (
    typeof window !== 'undefined' &&
    window.__TAURI__ &&
    window.__TAURI__.core &&
    typeof window.__TAURI__.core.invoke === 'function'
  ) {
    return window.__TAURI__.core.invoke;
  }
  return null;
}

function getListen() {
  if (
    typeof window !== 'undefined' &&
    window.__TAURI__ &&
    window.__TAURI__.event &&
    typeof window.__TAURI__.event.listen === 'function'
  ) {
    return window.__TAURI__.event.listen;
  }
  return null;
}

function flashError() {
  if (!input) {
    return;
  }
  input.classList.add('error');
  if (errorTimer !== null) {
    clearTimeout(errorTimer);
  }
  errorTimer = setTimeout(function () {
    input.classList.remove('error');
    errorTimer = null;
  }, 600);
}

if (form && input) {
  form.addEventListener('submit', function (event) {
    event.preventDefault();

    var rawInput = input.value;
    if (!rawInput.trim()) {
      return;
    }

    var invoke = getInvoke();
    if (!invoke) {
      warnNoTauriOnce();
      return;
    }

    Promise.resolve(invoke('navigate_to', { target: rawInput }))
      .then(function (normalizedUrl) {
        if (typeof normalizedUrl === 'string') {
          input.value = displayUrl(normalizedUrl);
        }
      })
      .catch(function (err) {
        console.warn(err);
        flashError();
      });
  });
}

navButtons.forEach(function (button) {
  button.addEventListener('click', function () {
    var nav = button.getAttribute('data-nav');
    var invoke = getInvoke();

    if (!invoke) {
      warnNoTauriOnce();
      return;
    }

    if (nav === 'back') {
      Promise.resolve(invoke('go_back')).catch(function (err) {
        console.warn(err);
      });
    } else if (nav === 'forward') {
      Promise.resolve(invoke('go_forward')).catch(function (err) {
        console.warn(err);
      });
    } else if (nav === 'reload') {
      Promise.resolve(invoke('reload_page')).catch(function (err) {
        console.warn(err);
      });
    } else if (nav === 'home') {
      Promise.resolve(invoke('go_home'))
        .then(function (homeUrl) {
          if (typeof homeUrl === 'string' && homeUrl && input) {
            input.value = displayUrl(homeUrl);
          }
        })
        .catch(function (err) {
          console.warn(err);
        });
    }
  });
});

document.addEventListener('keydown', function (event) {
  var isSelectAllShortcut = (event.ctrlKey || event.metaKey) && (event.key === 'l' || event.key === 'L');
  if (isSelectAllShortcut && input) {
    event.preventDefault();
    input.focus();
    input.select();
  }
});

if (!window.__TAURI__) {
  warnNoTauriOnce();
} else {
  var listen = getListen();
  if (listen) {
    Promise.resolve(
      listen('url-changed', function (event) {
        if (input && document.activeElement !== input && event && typeof event.payload === 'string') {
          input.value = displayUrl(event.payload);
        }
      })
    ).catch(function (err) {
      console.warn(err);
    });
  }
}
