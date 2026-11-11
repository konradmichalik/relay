import '@fontsource/ibm-plex-sans/latin-400.css';
import '@fontsource/ibm-plex-sans/latin-500.css';
import '@fontsource/ibm-plex-sans/latin-600.css';
import '@fontsource/ibm-plex-mono/latin-400.css';
import '@fontsource/ibm-plex-mono/latin-600.css';
import './lib/styles/tokens.css';
import './lib/styles/base.css';
import { mount } from 'svelte';
import App from './App.svelte';
import { listenToMenu } from './lib/commands';
import { locale } from './lib/i18n';

document.documentElement.lang = locale;

// Outside Tauri (Vite dev server, Playwright) there is no native menu to listen to.
if ('__TAURI_INTERNALS__' in window) {
  void listenToMenu();
}

const target = document.getElementById('app');
if (!target) {
  throw new Error('relay: #app is missing from index.html');
}

export default mount(App, { target });
