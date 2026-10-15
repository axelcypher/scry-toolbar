import { mount } from 'svelte';
import '../styles/base.css';
import Settings from './Settings.svelte';

const target = document.getElementById('app');
if (target) {
  mount(Settings, { target });
}
