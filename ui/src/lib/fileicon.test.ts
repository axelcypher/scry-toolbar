import { describe, expect, it } from 'vitest';
import { fileIconUrl } from './fileicon';

describe('fileIconUrl', () => {
  it('encodes the target and scales for the display', () => {
    expect(fileIconUrl('C:\\Program Files\\App\\app.exe', 20, 1.5)).toBe(
      'http://scry-icon.localhost/?s=30&t=C%3A%5CProgram%20Files%5CApp%5Capp.exe',
    );
    expect(fileIconUrl('shell:AppsFolder\\Calc!App', 400, 2)).toContain('s=256');
    expect(fileIconUrl('C:\\x', 4, 1)).toContain('s=16');
  });
});
