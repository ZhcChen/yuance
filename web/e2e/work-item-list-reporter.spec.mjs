import { expect, test } from './support/fixtures.mjs';

// 需求 / 任务 / Bug 列表：发布人列与发布人筛选（筛选项位于关键词正下方）。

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
  test(`${path} 显示发布人列并可按发布人筛选`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await login(page, path);
    const table = page.locator('.work-item-table');
    await expect(table).toBeVisible();
    const headers = await table.locator('thead th').allTextContents();
    const reporterIndex = headers.indexOf('发布人');
    expect(reporterIndex, headers.join('|')).toBeGreaterThan(-1);
    expect(headers[reporterIndex - 1]).toBe('处理人');
    expect(headers[reporterIndex + 1]).toBe('截止');
    const reporterCells = table.locator(`tbody tr td:nth-child(${reporterIndex + 1})`);
    expect(await reporterCells.count()).toBeGreaterThan(0);

    // 发布人筛选位于关键词正下方。
    const filters = page.locator('.work-item-filter-bar');
    const keywordBox = await page.locator('#work-item-filter-keyword').boundingBox();
    const reporterBox = await filters.locator('.work-item-filter-reporter').boundingBox();
    expect(keywordBox && reporterBox).toBeTruthy();
    expect(reporterBox.y).toBeGreaterThan(keywordBox.y + keywordBox.height);
    expect(Math.abs(reporterBox.x - keywordBox.x)).toBeLessThanOrEqual(2);

    await filters.locator('select[name="reporter_username"]').selectOption('yuance_admin');
    await filters.getByRole('button', { name: '筛选' }).click();
    await expect(page).toHaveURL(/reporter_username=yuance_admin/u);
    await expect(page.getByText(/发布人：yuance_admin/u)).toBeVisible();
    await expect(filters.locator('select[name="reporter_username"]')).toHaveValue('yuance_admin');
    const filteredNames = await table.locator(`tbody tr td:nth-child(${reporterIndex + 1})`).allTextContents();
    expect(filteredNames.length).toBeGreaterThan(0);
    expect(new Set(filteredNames.map((name) => name.trim())).size).toBe(1);
    expect(filteredNames[0].trim()).not.toBe('—');

    // 1280 宽度下新增列后表格仍不出现横向滚动。
    const overflow = await page.locator('.work-table-wrap').evaluate((element) => element.scrollWidth - element.clientWidth);
    expect(overflow).toBeLessThanOrEqual(1);

    await filters.getByRole('button', { name: '重置' }).click();
    await expect(page).not.toHaveURL(/reporter_username/u);
  });
}
