import { fireEvent, render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Icon from './Icon.svelte';

describe('Icon', () => {
  it('loads web icons through the backend, never from the network itself', async () => {
    const { container } = render(Icon, { props: { icon: { type: 'url', value: 'https://cdn.example.internal/photos.svg' }, size: 20 } });
    const img = container.querySelector('img');
    expect(img?.getAttribute('src')).toBe('http://scry-icon.localhost/remote?u=https%3A%2F%2Fcdn.example.internal%2Fphotos.svg');
    // Refused or not an image: the generic icon.
    await fireEvent.error(img!);
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('svg')).not.toBeNull();
  });

  it('shows inline images as they are', () => {
    const value = 'data:image/png;base64,iVBORw0KGgo=';
    const { container } = render(Icon, { props: { icon: { type: 'url', value } } });
    expect(container.querySelector('img')?.getAttribute('src')).toBe(value);
  });
});
