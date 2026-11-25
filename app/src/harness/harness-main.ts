import { mount } from 'svelte';
import HarnessApp from './HarnessApp.svelte';

const target = document.getElementById('app');
if (!target) {
  throw new Error('Missing #app root element');
}

mount(HarnessApp, { target });
