import './styles/tokens.css';
import './styles/reset.css';
import './styles/typography.css';
import './styles/primitives.css';

import { mount } from 'svelte';
import SettingsRoot from './SettingsRoot.svelte';

const target = document.getElementById('app');
if (!target) {
  throw new Error('Missing #app root element');
}

mount(SettingsRoot, { target });
