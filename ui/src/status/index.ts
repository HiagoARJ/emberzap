// Seção Status. Montagem: `<StatusPanel onOpenChat={…} />` já monta o visualizador e os
// editores em portal; para montá-los na raiz do App, use `mountOverlays={false}` + `<StatusOverlays/>`.
export { StatusOverlays, StatusPanel, type StatusPanelProps } from "./StatusPanel";
export { StatusViewer } from "./StatusViewer";
export { StatusComposer } from "./Composer";
export {
  closeComposer,
  closeStatusViewer,
  openMediaComposer,
  openMyStatus,
  openStatusViewer,
  openTextComposer,
  useStatusFeed,
  useStatusViewer,
} from "./store";
export { installSectionBackend, backendFromInvoker, type SectionApi, type SectionBackend } from "./backend";
