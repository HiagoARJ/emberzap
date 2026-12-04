// Seção Ligações. A casca monta:
//   <CallsPanel onOpenChat={(jid) => …} />   no lugar da lista de conversas
//   <CallsHome />                             na área da direita quando nenhuma conversa está aberta
//   <CallOverlay />                           sempre (ligação recebida / em andamento)
// O simulador `createMockCalls(emit)` (em `./mock-calls`) entra no `lib/mock.ts` da casca.
export { CallsPanel, type CallsPanelProps } from "./CallsPanel";
export { CallsHome } from "./CallsHome";
export { CallOverlay } from "./CallOverlay";
