import { mount } from 'svelte';
import '../styles/base.css';
import Launcher from './Launcher.svelte';

const target = document.getElementById('app');
if (target) {
  mount(Launcher, { target });
}
