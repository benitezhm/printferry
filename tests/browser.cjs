// Optional development check with Playwright, a running demo and PF_PASSWORD.
const {chromium} = require('playwright');
const assert = require('node:assert/strict');
(async () => {
  const browser = await chromium.launch({executablePath:process.env.CHROMIUM});
  try {
    const page = await browser.newPage({colorScheme:'light'});
    page.setDefaultTimeout(6000);
    page.on('pageerror', e => { throw e; });
    await page.goto(process.env.PF_URL || 'http://127.0.0.1:8787');
    await page.fill('#password', process.env.PF_PASSWORD);
    await page.click('#login button');
    await page.waitForSelector('#queue:enabled');
    for (const width of [1440,768,390,320]) {
      await page.setViewportSize({width,height:940});
      for (const theme of ['light','dark']) {
        await page.click('button[data-theme='+theme+']');
        assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
        await page.screenshot({path:'target/'+width+theme+'.png',fullPage:true});
      }
    }
    await page.reload();
    assert.equal(await page.getAttribute('html','data-theme'),'dark');
    await page.click('button[data-theme=system]');
    assert.equal(await page.getAttribute('html','data-theme'),'light');
    await page.emulateMedia({colorScheme:'dark'});
    await page.waitForSelector('html[data-theme=dark]');
    await page.selectOption('#queue','Office');
    await page.setInputFiles('#file','fixtures/label.pdf');
    await page.waitForSelector('#message.error');
    assert(await page.isDisabled('#send'));
    await page.selectOption('#queue','Thermal');
    for (const [file, preset, pages] of [['a6-batch','a6',5],['4x6','shipping',1],['carrier-pair','carrier',2]]) {
      await page.setInputFiles('#file','fixtures/' + file + '.pdf');
      await page.waitForSelector('#send:enabled');
      assert.equal(await page.inputValue('#preset'),preset);
      assert.match(await page.innerText('#hint'),new RegExp('^'+pages+' page'));
    }
    assert.equal(await page.locator('.job').count(),0);
    await page.click('#plus');
    await page.click('#send');
    await page.waitForSelector('.job');
    assert.match(await page.innerText('.job'),/2 pages · 2 copies/);
    await page.getByText('completed',{exact:true}).waitFor({timeout:16000});
    await Promise.all([page.waitForResponse(r => r.url().endsWith('/ui/printers')), page.click('#refresh')]);
    await page.setViewportSize({width:768,height:1024});
    await page.selectOption('#queue','Office');
    const pdf = require('node:fs').readFileSync('fixtures/a4.pdf');
    const transfer = await page.evaluateHandle(bytes => {
      const dt = new DataTransfer();
      dt.items.add(new File([new Uint8Array(bytes)], 'test.pdf', {type:'application/pdf'}));
      return dt;
    }, Array.from(pdf));
    await page.dispatchEvent('#drop','drop',{dataTransfer:transfer});
    await page.click('#send');
    await page.waitForSelector('.job:nth-child(2)');
    await page.screenshot({path:'target/jobs.png',fullPage:true});
    await page.click('#logout');
    await page.waitForSelector('#login');
    console.log('Demo browser workflow passed');
  } finally { await browser.close(); }
})().catch(err => {console.error(err);process.exitCode=1;});
