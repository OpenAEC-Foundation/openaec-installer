import { expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { connectHeatloss } from "./heatlossSave";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

test("only the Heatloss frame gets a channel and each tab retains its own target", async () => {
  let port!: MessagePort;
  const postMessage = vi.fn((_msg, _origin, ports) => { port = ports[0]; });
  const frame = { src: "https://example.com", isConnected: true, closest: () => null,
    contentWindow: { postMessage } } as unknown as HTMLIFrameElement;
  const id = "open-heatloss-studio";
  connectHeatloss(frame, id);
  frame.src = "https://open-heatloss-studio.open-aec.com/";
  connectHeatloss(frame, "other");
  expect(postMessage).not.toHaveBeenCalled();
  const close = connectHeatloss(frame, id);
  const save = (id: string, saveAs: boolean) => new Promise(resolve => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = e => { port1.close(); resolve(e.data); };
    port.postMessage({ id, saveAs, json: "{}", suggested: "project" }, [port2]);
  });
  vi.mocked(invoke).mockResolvedValueOnce({ token: "A", name: "one" })
    .mockResolvedValueOnce({ token: "B", name: "two" }).mockResolvedValueOnce(null)
    .mockResolvedValueOnce({ token: "A", name: "one" });
  expect(await save("1", true)).toEqual({ name: "one" });
  await save("2", false);
  expect(await save("1", true)).toEqual({ name: null });
  await save("1", false);
  expect(vi.mocked(invoke).mock.calls.map(([, args]) => (args as {token: string}).token))
    .toEqual(["1", "2", "1", "1"]);
  vi.mocked(invoke).mockResolvedValueOnce({ id: "3", name: "three", json: "{}" });
  const result = await new Promise(resolve => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = e => { port1.close(); resolve(e.data); };
    port.postMessage({ action: "open" }, [port2]);
  });
  expect(result).toEqual({ opened: { id: "3", name: "three", json: "{}" } });
  expect(invoke).toHaveBeenLastCalledWith("heatloss_open");
  port.close();
  close?.();
});
