import { expect, test } from './support/fixtures.mjs';

// 需求 / 任务 / Bug 列表展示创建时间列，且默认按创建时间倒序。

async function login(page, entryPath) {
  await page.goto(entryPath);
  await expect(page).toHaveURL(/\/web\/login/);
  await page.locator('input[name="username"]').fill('yuance_admin');
  await page.locator('input[name="password"]').fill('Yuance@2026Dev!');
  await Promise.all([
    page.waitForURL((url) => !url.pathname.startsWith('/web/login')),
    page.getByRole('button', { name: '登录' }).click(),
  ]);
}

for (const path of ['/web/app/requirements', '/web/app/tasks', '/web/app/bugs']) {
  test(`${path} 列表包含创建时间列并默认按创建时间倒序`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await login(page, path);
    const table = page.locator('.work-item-table');
    await expect(table).toBeVisible();
    const headers = await table.locator('thead th').allTextContents();
    const createdIndex = headers.indexOf('创建');
    expect(createdIndex, headers.join('|')).toBeGreaterThan(-1);
    expect(headers.indexOf('更新')).toBe(createdIndex + 1);
    const createdCells = await table.locator(`tbody tr td:nth-child(${createdIndex + 1})`).allTextContents();
    expect(createdCells.length).toBeGreaterThan(0);
    for (const text of createdCells) expect(text.trim()).toMatch(/\d/u);
    await expect(page.locator('#work-item-filter-sort-native')).toHaveValue('created_desc');
    // 1280 宽度下新增列后表格仍不出现横向滚动，操作列可见。
    const overflow = await page.locator('.work-table-wrap').evaluate((element) => element.scrollWidth - element.clientWidth);
    expect(overflow).toBeLessThanOrEqual(1);
  });
}
