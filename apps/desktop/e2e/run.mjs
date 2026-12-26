// Uji ujung ke ujung pada aplikasi sungguhan (Windows, lewat WebView2).
// Pemakaian: npx tauri build --debug --no-bundle && npm run e2e
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { chromium } from "playwright-core";

const root = resolve(import.meta.dirname, "../../..");
const exe = process.env.HRIS_EXE ?? join(root, "target/debug/hris-desktop.exe");
const shots = process.env.HRIS_SHOTS;
const data = mkdtempSync(join(tmpdir(), "hris-e2e-"));
const port = 9333;
if (shots) mkdirSync(shots, { recursive: true });

const app = spawn(exe, [], {
  env: { ...process.env, HRIS_DATA_DIR: join(data, "app"), WEBVIEW2_USER_DATA_FOLDER: join(data, "webview"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
  stdio: "inherit",
});
let failed = false;
let browser;

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function connect() {
  for (let i = 0; i < 60; i++) {
    try {
      return await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
    } catch {
      await wait(250);
    }
  }
  throw new Error("aplikasi tidak membuka jendela");
}
async function pageWhere(test) {
  for (let i = 0; i < 60; i++) {
    for (const p of browser.contexts().flatMap((c) => c.pages())) if (await test(p).catch(() => false)) return p;
    await wait(200);
  }
  throw new Error("jendela tidak ditemukan");
}
const labelOf = (p) => p.evaluate(() => window.__TAURI_INTERNALS__.metadata.currentWindow.label);
const windowNamed = (name) => pageWhere(async (p) => (await labelOf(p)) === name);
const step = async (name, work) => {
  const start = Date.now();
  await work();
  console.log(`lulus  ${name} (${Date.now() - start} md)`);
};
const shot = (p, name) => (shots ? p.screenshot({ path: join(shots, `${name}.png`) }) : undefined);
const expect = (ok, why) => {
  if (!ok) throw new Error(why);
};

try {
  browser = await connect();
  const main = await windowNamed("main");
  main.setDefaultTimeout(8000);
  const problems = [];
  main.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  main.on("pageerror", (e) => problems.push(String(e)));
  const nav = (name) => main.getByRole("navigation").getByRole("button", { name: new RegExp(`^${name}`) }).click();
  const heading = (name) => main.getByRole("heading", { level: 1, name }).waitFor();

  await step("mode demo dan masuk sebagai admin", async () => {
    await main.getByRole("button", { name: "Buka mode demo" }).click();
    await main.getByRole("button", { name: "Masuk sebagai admin" }).waitFor();
    await shot(main, "01-masuk");
    await main.getByRole("button", { name: "Masuk sebagai admin" }).click();
    await main.getByText("Rekomendasi agen hari ini").waitFor();
    await shot(main, "02-ringkasan");
  });

  await step("cakupan performa bisa diganti", async () => {
    for (const s of ["Hari", "Bulan", "Kuartal", "Minggu"]) {
      await main.getByText(s, { exact: true }).click();
      await main.locator(".figures dd").first().waitFor();
    }
  });

  let staff;
  await step("alur izin: simulasi, setujui izin, setujui penerima", async () => {
    await main.getByRole("button", { name: "Simulasikan izin mendadak" }).click();
    await heading("Persetujuan");
    await main.getByRole("button", { name: "Setujui izin" }).waitFor();
    await shot(main, "03-izin");
    await main.getByRole("button", { name: "Setujui izin" }).click();
    await main.getByRole("heading", { name: /Alihkan .Stok opname gudang B. ke Bima Saputra/ }).waitFor();
    await main.getByText(/Bandingkan \d+ kandidat/).click();
    await shot(main, "04-penerima");
    await main.getByRole("button", { name: "Setujui", exact: true }).click();
    await main.getByText("Tugas ditawarkan ke pegawai.").waitFor();
  });

  await step("staf menerima tugas di jendelanya sendiri", async () => {
    await nav("Ringkasan");
    await main.getByRole("button", { name: "Buka jendela Bima" }).click();
    staff = await windowNamed("staff");
    staff.setDefaultTimeout(8000);
    await staff.getByRole("heading", { name: /Tugas alihan/ }).waitFor();
    await shot(staff, "05-staf-tawaran");
    await staff.getByRole("button", { name: "Terima tugas" }).click();
    await staff.getByText("Tugas diterima.").waitFor();
    await staff.getByRole("heading", { name: "Stok opname gudang B", exact: true }).waitFor();
  });

  await step("presensi staf muncul di ringkasan admin dalam 5 detik", async () => {
    const button = staff.getByRole("button", { name: "Presensi masuk" });
    const cell = main.locator("tr", { hasText: "Bima Saputra" }).getByText("Belum hadir");
    const before = await cell.count();
    const start = Date.now();
    await button.click();
    await staff.getByText("Presensi masuk tercatat.").waitFor();
    if (before) await cell.waitFor({ state: "detached", timeout: 5000 });
    expect(Date.now() - start < 5000, "terlalu lama");
    await shot(staff, "06-staf");
  });

  await step("email diperiksa lalu disimpan sebagai berkas", async () => {
    await nav("Persetujuan");
    await main.getByRole("button", { name: "Setujui dan kirim" }).waitFor();
    await shot(main, "07-email");
    await main.getByRole("button", { name: "Setujui dan kirim" }).click();
    await main.getByText("Email masuk antrean kirim.").waitFor();
    await nav("Log agen");
    await main.getByText("Semua tugas yang terganggu sudah ditangani.").waitFor();
    await shot(main, "08-log");
    expect(readdirSync(join(data, "app/email")).length === 2, "jumlah berkas email salah");
    await main.getByText("Audit", { exact: true }).click();
    await main.getByText("Rantai log utuh.").waitFor();
  });

  await step("jendela mengambang menjawab KPI terendah", async () => {
    await main.getByRole("button", { name: "Tanya agen" }).click();
    const float = await windowNamed("float");
    float.setDefaultTimeout(8000);
    await float.getByRole("button", { name: /KPI-nya paling rendah/ }).waitFor();
    await float.getByLabel("Pertanyaan untuk agen").fill("Siapa yang KPI-nya paling rendah bulan lalu, dan kenapa?");
    await float.keyboard.press("Enter");
    await float.getByText("Kemungkinan sebab.").waitFor();
    expect((await float.locator(".answer").innerText()).includes("Eka Nugroho"), "nama tidak tampil");
    await shot(float, "09-tanya");
  });

  await step("payroll: perbaiki, kunci dengan PIN", async () => {
    await nav("Cek payroll");
    await main.getByRole("button", { name: "Koreksi presensi" }).waitFor();
    await shot(main, "10-payroll");
    await main.getByRole("button", { name: "Koreksi presensi" }).click();
    await main.getByLabel("Jam masuk").fill("13:00");
    await main.getByLabel("Jam pulang").fill("23:59");
    await main.getByLabel("Alasan").fill("Mesin presensi mati");
    await main.getByRole("button", { name: "Simpan koreksi" }).click();
    await main.getByRole("button", { name: "Isi status PTKP" }).click();
    await main.getByRole("dialog").getByRole("button", { name: "Simpan" }).click();
    await main.getByRole("button", { name: "Kunci dan terbitkan slip" }).click();
    await main.getByLabel("PIN admin").fill("246810");
    await shot(main, "11-kunci");
    await main.getByRole("button", { name: "Kunci dan terbitkan", exact: true }).click();
    await main.getByText(/dikunci dan slip diterbitkan/).waitFor();
  });

  await step("slip gaji dan penjelasannya tampil untuk staf", async () => {
    await staff.getByRole("button", { name: /^Rincian slip/ }).first().click();
    await staff.getByRole("dialog").getByText(/Gaji diterima (naik|turun|sama)/).waitFor();
    await shot(staff, "12-slip");
    await staff.getByRole("button", { name: "Tutup" }).click();
  });

  await step("halaman lain terbuka tanpa galat", async () => {
    for (const [name, text] of [
      ["Log presensi", "Ekspor CSV"],
      ["Shift", "Minggu berikutnya"],
      ["Tugas", "Beban per pegawai"],
      ["Pegawai", "Tambah pegawai"],
      ["Pengaturan", "Simpan model"],
    ]) {
      await nav(name);
      await heading(name);
      await main.getByText(text).first().waitFor();
      if (name === "Pegawai") {
        for (const unit of ["Gudang", "Kantor", "Kasir", "Toko"]) {
          await main.getByRole("heading", { level: 2, name: unit }).waitFor();
        }
        await main.getByRole("button", { name: /^Kantor\b/ }).click();
        await main.getByRole("heading", { level: 2, name: "Kantor" }).waitFor();
        expect((await main.getByRole("heading", { level: 2, name: "Gudang" }).count()) === 0, "saringan unit tidak menyembunyikan unit lain");
        await main.locator(".unit-lead").getByText("Hendra Gunawan").waitFor();
        await shot(main, "20-pegawai-kantor");
        await main.getByRole("button", { name: "Atur pemimpin" }).click();
        await main.getByRole("dialog").getByRole("heading", { name: "Pemimpin tim Kantor" }).waitFor();
        await main.getByRole("dialog").getByLabel("Pemimpin tim", { exact: true }).selectOption("P-001");
        await main.getByRole("dialog").getByRole("button", { name: "Simpan pemimpin" }).click();
        await main.getByText("Pemimpin tim Kantor diperbarui.").waitFor();
        await main.locator(".unit-lead").getByText("Sari Wulandari").waitFor();
        await main.locator("tbody tr.lead-row").getByText("Sari Wulandari").waitFor();
        await main.getByRole("button", { name: /^Semua tim\b/ }).click();
        await main.getByRole("heading", { level: 2, name: "Gudang" }).waitFor();
      }
      await shot(main, `20-${name.toLowerCase().replace(" ", "-")}`);
    }
  });

  await step("semua kontrol punya nama untuk pembaca layar", async () => {
    for (const p of [main, staff]) {
      const nameless = await p.evaluate(() =>
        [...document.querySelectorAll("button, input, select, textarea")]
          .filter((e) => !(e.getAttribute("aria-label") || e.textContent?.trim() || e.labels?.length))
          .map((e) => e.outerHTML.slice(0, 120)),
      );
      expect(nameless.length === 0, `tanpa nama: ${nameless.join("; ")}`);
    }
  });

  expect(problems.length === 0, `galat di konsol: ${problems.join("; ")}`);
  console.log("\nSemua langkah lulus.");
} catch (e) {
  failed = true;
  console.error("\nGAGAL:", e);
  if (browser && shots) for (const [i, p] of browser.contexts().flatMap((c) => c.pages()).entries()) await p.screenshot({ path: join(shots, `gagal-${i}.png`) }).catch(() => {});
} finally {
  await browser?.close().catch(() => {});
  app.kill();
  await wait(1500);
  try {
    rmSync(data, { recursive: true, force: true, maxRetries: 5, retryDelay: 400 });
  } catch {
    console.warn(`folder uji tertinggal: ${data}`);
  }
  process.exit(failed ? 1 : 0);
}
