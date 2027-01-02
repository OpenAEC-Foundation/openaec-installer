import { expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { appById } from "../data/catalog";
import { connectFiles, frameUrl } from "./webFiles";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const heatloss = appById("open-heatloss-studio")!;

/** Een frame, met de poort die de webtool krijgt. */
function open(app = heatloss, hidden = false) {
  const sent = vi.fn();
  const frame = { isConnected: true, closest: () => (hidden ? {} : null), contentWindow: { postMessage: sent } } as unknown as HTMLIFrameElement;
  const problem = vi.fn();
  const close = connectFiles(frame, app, problem);
  const ask = (data: unknown) =>
    new Promise((resolve) => {
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = (e) => (port1.close(), resolve(e.data));
      sent.mock.calls[0][2][0].postMessage(data, [port2]);
    });
  return { sent, ask, close, problem };
}

it("geeft alleen een webtool met bestanden een kanaal, en alleen op zijn eigen adres", () => {
  expect(open(appById("open-books")).sent).not.toHaveBeenCalled();
  const { sent, close } = open();
  expect(sent.mock.calls[0].slice(0, 2)).toEqual([{ type: "openaec.heatloss.save.v1", open: true, formats: ["ifcx", "ifcenergy", "json"] }, "https://open-heatloss-studio.open-aec.com"]);
  close?.();
  expect(frameUrl(heatloss, 3)).toBe("https://open-heatloss-studio.open-aec.com/?installerSave=2&reload=3");
});

it("opent en bewaart, en geeft nooit een pad door", async () => {
  const { ask, close, problem } = open();
  vi.mocked(invoke).mockResolvedValueOnce({ id: "3", name: "three", json: "{}" });
  expect(await ask({ action: "open" })).toEqual({ opened: { id: "3", name: "three", json: "{}" } });
  const save = { id: "3", json: "{}", suggested: "project", saveAs: false };
  vi.mocked(invoke).mockResolvedValueOnce({ token: "3", name: "three" });
  expect(await ask(save)).toEqual({ name: "three" });
  expect(invoke).toHaveBeenLastCalledWith("web_file_save", { toolId: heatloss.id, token: "3", saveAs: false, suggested: "project", json: "{}" });
  vi.mocked(invoke).mockResolvedValueOnce(null);
  expect(await ask({ ...save, saveAs: true })).toEqual({ name: null });
  // De gebruiker ziet wat er misging, de webtool niet waar het bestand staat.
  vi.mocked(invoke).mockRejectedValueOnce("/home/someone/x.ifcenergy cannot be written.");
  expect(JSON.stringify(await ask(save))).not.toContain("someone");
  expect(problem).toHaveBeenLastCalledWith("/home/someone/x.ifcenergy cannot be written.");
  close?.();
});

it("doet niets bij een vreemde vraag of op de achtergrond", async () => {
  vi.mocked(invoke).mockClear();
  const [front, back] = [open(), open(heatloss, true)];
  expect(await front.ask({ id: 1 })).toHaveProperty("error");
  expect(await back.ask({ action: "open" })).toHaveProperty("error");
  expect(invoke).not.toHaveBeenCalled();
  front.close?.();
  back.close?.();
});
