import { expect, test } from '@playwright/test';

test('shows the greeting page', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading')).toHaveText('Hello policy');
});
