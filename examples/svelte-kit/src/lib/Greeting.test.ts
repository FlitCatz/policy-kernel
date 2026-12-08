import { render } from 'svelte/server';
import { expect, test } from 'vitest';
import Greeting from './Greeting.svelte';

test('renders the selected greeting', () => {
  const { body } = render(Greeting, { props: { name: 'policy' } });
  expect(body).toContain('<h1>Hello policy</h1>');
});
