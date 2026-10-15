<script lang="ts">
  import {
    Activity,
    AppWindow,
    Box,
    Calculator,
    Cloud,
    Container,
    Copy,
    Database,
    ExternalLink,
    File,
    FileText,
    Folder,
    GitBranch,
    Globe,
    House,
    KeyRound,
    Lightbulb,
    Link,
    List,
    Monitor,
    NotebookText,
    Play,
    Power,
    RefreshCw,
    RotateCw,
    Search,
    Server,
    Settings,
    Shield,
    Sparkles,
    Square,
    Terminal,
    Trash2,
    TriangleAlert,
    Wifi,
  } from '@lucide/svelte';
  import type { Component } from 'svelte';
  import type { Icon } from './types';

  let { icon = undefined, size = 20 }: { icon?: Icon | null; size?: number } = $props();

  const builtin: Record<string, Component> = {
    activity: Activity,
    alert: TriangleAlert,
    app: AppWindow,
    box: Box,
    calculator: Calculator,
    cloud: Cloud,
    container: Container,
    copy: Copy,
    database: Database,
    external: ExternalLink,
    file: FileText,
    folder: Folder,
    git: GitBranch,
    globe: Globe,
    home: House,
    key: KeyRound,
    light: Lightbulb,
    link: Link,
    list: List,
    note: NotebookText,
    play: Play,
    power: Power,
    refresh: RefreshCw,
    restart: RotateCw,
    scry: Sparkles,
    search: Search,
    server: Server,
    settings: Settings,
    shield: Shield,
    stop: Square,
    terminal: Terminal,
    trash: Trash2,
    vm: Monitor,
    wifi: Wifi,
  };

  /** Only https and inline images are shown; anything else falls back to a generic icon. */
  function safeUrl(url: string): boolean {
    return url.startsWith('https://') || url.startsWith('data:image/');
  }

  const Builtin = $derived(icon?.type === 'builtin' ? (builtin[icon.value] ?? Search) : File);
</script>

{#if icon?.type === 'url' && safeUrl(icon.value)}
  <img class="icon-img" src={icon.value} alt="" width={size} height={size} referrerpolicy="no-referrer" />
{:else if icon?.type === 'glyph'}
  <span class="glyph" style:font-size="{size * 0.9}px" aria-hidden="true">{icon.value}</span>
{:else}
  <Builtin size={size} strokeWidth={1.75} aria-hidden="true" />
{/if}

<style>
  .icon-img {
    object-fit: contain;
    border-radius: 4px;
  }

  .glyph {
    display: inline-flex;
    width: 1.2em;
    justify-content: center;
    line-height: 1;
  }
</style>
