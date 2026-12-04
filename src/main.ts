import { mount } from 'svelte';
import App from './App.svelte';
import './tokens.css';
import './app.css';
import './editor.css';
import './n2.css';
import './n3.css';
import './n4.css';
import './n5.css';

mount(App, { target: document.getElementById('app')! });
