// Lista estática e enxuta de emoji com palavras-chave em pt-BR para a busca. Uma linha por
// emoji: o caractere e, depois do espaço, as palavras.

export interface EmojiCategory {
  id: string;
  label: string;
  icon: string;
  items: { emoji: string; keywords: string }[];
}

const RAW: [string, string, string, string][] = [
  [
    "smileys",
    "Smileys e pessoas",
    "😀",
    `😀 sorriso feliz alegre
😃 sorriso feliz olhos
😄 sorriso rindo feliz
😁 sorrisão dentes
😆 rindo gargalhada
😅 suando nervoso rindo
🤣 rolando de rir gargalhada
😂 chorando de rir lágrimas risada kkk
🙂 sorriso leve
🙃 de cabeça para baixo ironia
😉 piscando piscadinha
😊 sorriso corado fofo
😇 anjo inocente auréola
🥰 apaixonado corações amor
😍 olhos de coração apaixonado
🤩 estrelas deslumbrado
😘 beijo coração
😗 beijo
😚 beijo olhos fechados
😋 delícia gostoso língua
😛 língua
😜 língua piscando brincadeira
🤪 maluco doido
😝 língua olhos fechados
🤑 dinheiro rico
🤗 abraço
🤭 mão na boca ops risadinha
🤫 silêncio segredo
🤔 pensando hmm dúvida
🤐 boca fechada zíper
🤨 desconfiado sobrancelha
😐 neutro sem expressão
😑 sem expressão
😶 sem boca calado
😏 sorriso de lado malicioso
😒 entediado descontente
🙄 revirando os olhos
😬 careta constrangido
😮‍💨 suspiro alívio
🤥 mentiroso pinóquio
😌 aliviado tranquilo
😔 pensativo triste
😪 sono
🤤 babando
😴 dormindo sono zzz
😷 máscara doente
🤒 termômetro febre doente
🤕 machucado curativo
🤢 enjoado náusea
🤮 vomitando
🤧 espirro gripe
🥵 calor quente
🥶 frio gelado
🥴 tonto bêbado
😵 tonto atordoado
🤯 cabeça explodindo chocado
🤠 caubói chapéu
🥳 festa comemoração aniversário
😎 óculos escuros legal
🤓 nerd óculos
🧐 monóculo analisando
😕 confuso
😟 preocupado
🙁 triste levemente
😮 boca aberta surpreso uau
😯 surpreso
😲 espantado chocado
😳 envergonhado corado
🥺 pidão por favor olhos
😦 assustado
😧 angustiado
😨 com medo
😰 ansioso suando
😥 triste aliviado
😢 chorando lágrima triste
😭 chorando muito berrando
😱 gritando medo
😖 confuso frustrado
😣 perseverante
😞 decepcionado
😓 suado cansado
😩 exausto cansado
😫 cansado
🥱 bocejo sono tédio
😤 bufando triunfo
😡 bravo raiva vermelho
😠 bravo irritado
🤬 xingando palavrão
😈 diabinho sorrindo
👿 diabinho bravo
💀 caveira morri
💩 cocô
🤡 palhaço
👻 fantasma
👽 alienígena et
🤖 robô
😺 gato sorrindo
😻 gato apaixonado
🙈 macaco não vejo vergonha
🙉 macaco não escuto
🙊 macaco não falo
👋 tchau oi acenando mão
🤚 mão levantada
✋ mão pare
🖖 vulcano
👌 ok perfeito
🤌 italiano dedos juntos
🤏 pouquinho
✌️ paz vitória
🤞 dedos cruzados sorte
🤟 te amo
🤘 rock
🤙 me liga hang loose
👈 apontando esquerda
👉 apontando direita
👆 apontando cima
👇 apontando baixo
☝️ indicador um
👍 joinha legal positivo curti sim
👎 negativo não curti
✊ punho
👊 soco
🤛 soco esquerda
🤜 soco direita
👏 palmas aplausos parabéns
🙌 mãos para cima comemoração
👐 mãos abertas
🤲 mãos juntas
🤝 aperto de mão acordo
🙏 por favor obrigado reza amém mãos juntas
✍️ escrevendo
💅 unhas esmalte
💪 forte músculo braço
🧠 cérebro inteligente
👀 olhos olhando
👁️ olho
👄 boca
💋 beijo marca
👶 bebê
🧒 criança
👦 menino
👧 menina
🧑 pessoa
👨 homem
👩 mulher
🧓 idoso
👴 vovô
👵 vovó
🤷 sei lá dar de ombros
🤦 facepalm vergonha
🙋 levantando a mão eu
🙅 não proibido
🙆 ok
💁 informação
🙇 reverência desculpa
👨‍💻 programador homem computador
👩‍💻 programadora mulher computador
👨‍🍳 cozinheiro
👩‍⚕️ médica saúde
👮 policial
🕺 dançando homem
💃 dançando mulher
👯 coelhinhas dança
🚶 andando
🏃 correndo
👨‍👩‍👧 família
💑 casal coração
👫 casal`,
  ],
  [
    "hearts",
    "Corações e símbolos",
    "❤️",
    `❤️ coração vermelho amor
🧡 coração laranja
💛 coração amarelo
💚 coração verde
💙 coração azul
💜 coração roxo
🤎 coração marrom
🖤 coração preto
🤍 coração branco
💔 coração partido
❣️ exclamação coração
💕 dois corações
💞 corações girando
💓 coração batendo
💗 coração crescendo
💖 coração brilhando
💘 coração flecha cupido
💝 coração presente
💯 cem pontos perfeito
💢 raiva
💥 colisão explosão
💫 tonto estrela
💦 gotas suor
💨 vento correndo rápido
💬 balão conversa
💭 pensamento balão
💤 sono zzz
✅ certo feito check
☑️ caixa marcada
✔️ certo
❌ errado x
❎ x
➕ mais
➖ menos
❓ pergunta interrogação
❗ exclamação
‼️ dupla exclamação
⁉️ exclamação interrogação
⚠️ atenção aviso
🚫 proibido
⛔ entrada proibida
🔞 proibido menores
♻️ reciclagem
🔴 círculo vermelho
🟠 círculo laranja
🟡 círculo amarelo
🟢 círculo verde
🔵 círculo azul
🟣 círculo roxo
⚫ círculo preto
⚪ círculo branco
🔶 losango laranja
🔷 losango azul
⭐ estrela
🌟 estrela brilhante
✨ brilhos
⚡ raio energia
🔥 fogo top
🎵 nota musical
🎶 notas musicais
➡️ seta direita
⬅️ seta esquerda
⬆️ seta cima
⬇️ seta baixo
🔁 repetir
🔄 atualizar
🆗 ok
🆕 novo
🆓 grátis
1️⃣ um número
2️⃣ dois número
3️⃣ três número
#️⃣ hashtag
©️ copyright
®️ registrado
™️ marca`,
  ],
  [
    "nature",
    "Animais e natureza",
    "🐶",
    `🐶 cachorro cão
🐱 gato
🐭 rato
🐹 hamster
🐰 coelho
🦊 raposa
🐻 urso
🐼 panda
🐨 coala
🐯 tigre
🦁 leão
🐮 vaca
🐷 porco
🐸 sapo
🐵 macaco
🐔 galinha
🐧 pinguim
🐦 pássaro
🐤 pintinho
🦆 pato
🦅 águia
🦉 coruja
🦇 morcego
🐺 lobo
🐴 cavalo
🦄 unicórnio
🐝 abelha
🐛 lagarta
🦋 borboleta
🐌 caracol
🐞 joaninha
🐜 formiga
🕷️ aranha
🐢 tartaruga
🐍 cobra
🦎 lagartixa
🐙 polvo
🦑 lula
🦀 caranguejo
🐠 peixe tropical
🐟 peixe
🐬 golfinho
🐳 baleia
🦈 tubarão
🐊 jacaré crocodilo
🦒 girafa
🐘 elefante
🦜 papagaio arara
🐕 cachorro
🐈 gato
🌵 cacto
🎄 árvore de natal
🌲 pinheiro
🌳 árvore
🌴 palmeira coqueiro
🌱 broto planta
🌿 erva folha
🍀 trevo sorte
🍁 folha bordo outono
🍂 folhas caídas
🌷 tulipa
🌹 rosa flor
🌺 hibisco flor
🌸 flor de cerejeira
🌼 flor
🌻 girassol
🌞 sol sorrindo
🌝 lua cheia
🌙 lua
🌍 terra mundo
🌈 arco-íris
☀️ sol
⛅ sol nuvem
☁️ nuvem
🌧️ chuva
⛈️ tempestade
❄️ neve floco
☃️ boneco de neve
🌊 onda mar
💧 gota água`,
  ],
  [
    "food",
    "Comidas e bebidas",
    "🍔",
    `🍏 maçã verde
🍎 maçã
🍐 pera
🍊 laranja tangerina
🍋 limão
🍌 banana
🍉 melancia
🍇 uva
🍓 morango
🍒 cereja
🍑 pêssego
🥭 manga
🍍 abacaxi
🥥 coco
🥝 kiwi
🍅 tomate
🥑 abacate
🥦 brócolis
🥕 cenoura
🌽 milho
🌶️ pimenta
🥔 batata
🍞 pão
🥐 croissant
🧀 queijo
🥚 ovo
🍳 ovo frito
🥓 bacon
🥩 carne bife
🍗 frango coxa
🍖 carne osso churrasco
🌭 cachorro-quente
🍔 hambúrguer
🍟 batata frita
🍕 pizza
🥪 sanduíche
🌮 taco
🌯 burrito
🥗 salada
🍝 macarrão espaguete
🍜 lámen sopa
🍣 sushi
🍤 camarão
🍙 bolinho de arroz
🍚 arroz
🍛 curry
🍦 sorvete
🍩 rosquinha donut
🍪 biscoito cookie
🎂 bolo aniversário
🍰 bolo fatia
🧁 cupcake
🍫 chocolate
🍬 bala doce
🍭 pirulito
🍿 pipoca
☕ café
🍵 chá
🧉 chimarrão mate
🥤 refrigerante copo
🧃 suco caixinha
🍺 cerveja
🍻 brinde cervejas
🥂 brinde taças champanhe
🍷 vinho
🍸 drinque coquetel
🍹 drinque tropical
🥃 uísque
🧊 gelo`,
  ],
  [
    "activity",
    "Atividades",
    "⚽",
    `⚽ futebol bola
🏀 basquete
🏈 futebol americano
⚾ beisebol
🎾 tênis
🏐 vôlei
🏓 pingue-pongue
🏸 badminton
🥊 boxe luva
🥋 judô artes marciais
⛳ golfe
🏊 natação
🚴 ciclismo bicicleta
🏋️ academia musculação peso
🧘 ioga meditação
🏆 troféu campeão
🥇 medalha ouro primeiro
🥈 medalha prata
🥉 medalha bronze
🏅 medalha
🎖️ condecoração
🎫 ingresso
🎟️ ingressos
🎪 circo
🎭 teatro
🎨 arte pintura
🎬 cinema filme claquete
🎤 microfone cantar karaokê
🎧 fone de ouvido música
🎼 partitura
🎹 piano teclado
🥁 bateria tambor
🎷 saxofone
🎺 trompete
🎸 guitarra violão
🎻 violino
🎲 dado jogo
♟️ xadrez
🎯 alvo dardo
🎳 boliche
🎮 videogame controle
🕹️ joystick
🧩 quebra-cabeça
🎉 festa confete comemoração parabéns
🎊 confete
🎈 balão festa
🎁 presente
🎀 laço
🪅 piñata`,
  ],
  [
    "travel",
    "Viagens e lugares",
    "🚗",
    `🚗 carro
🚕 táxi
🚙 suv carro
🚌 ônibus
🏎️ carro de corrida
🚓 viatura polícia
🚑 ambulância
🚒 bombeiros
🚚 caminhão
🚜 trator
🛵 moto scooter
🏍️ moto
🚲 bicicleta
🛴 patinete
🚨 sirene
🚦 semáforo
🚧 obras
⛽ posto gasolina
🚢 navio
⛵ veleiro
🚤 lancha
✈️ avião viagem
🛫 decolagem
🛬 pouso
🚁 helicóptero
🚀 foguete
🛸 disco voador
🚉 estação trem
🚇 metrô
🗺️ mapa
🧭 bússola
🏔️ montanha neve
⛰️ montanha
🏕️ acampamento
🏖️ praia guarda-sol
🏝️ ilha
🏜️ deserto
🏠 casa
🏡 casa jardim
🏢 prédio escritório
🏥 hospital
🏦 banco
🏨 hotel
🏪 loja conveniência
🏫 escola
⛪ igreja
🕌 mesquita
🗽 estátua da liberdade
🗼 torre
🏰 castelo
🎡 roda gigante
🎢 montanha-russa
⛲ fonte
🌃 noite cidade
🌅 nascer do sol
🌇 pôr do sol
🌉 ponte noite`,
  ],
  [
    "objects",
    "Objetos",
    "💡",
    `⌚ relógio
📱 celular
💻 notebook computador
⌨️ teclado
🖥️ monitor computador
🖨️ impressora
🖱️ mouse
💾 disquete salvar
💿 cd
📷 câmera foto
📸 câmera flash foto
📹 filmadora
🎥 câmera de cinema
📞 telefone
☎️ telefone fixo
📺 televisão tv
📻 rádio
🔋 bateria
🔌 tomada
💡 lâmpada ideia
🔦 lanterna
🕯️ vela
💸 dinheiro voando gasto
💵 dinheiro nota dólar
💰 saco de dinheiro
💳 cartão crédito
💎 diamante joia
⚖️ balança justiça
🔧 chave inglesa ferramenta
🔨 martelo
⚙️ engrenagem configuração
🔩 parafuso
🧰 caixa de ferramentas
🧲 ímã
💣 bomba
🔪 faca
🛡️ escudo
🔮 bola de cristal
💊 remédio pílula
💉 seringa vacina
🩺 estetoscópio
🧬 dna
🔬 microscópio
🔭 telescópio
🧹 vassoura
🧺 cesta
🧻 papel higiênico
🚿 chuveiro
🛁 banheira
🔑 chave
🗝️ chave antiga
🚪 porta
🛋️ sofá
🛏️ cama
🧸 ursinho de pelúcia
🖼️ quadro
🛒 carrinho de compras
🎒 mochila
👓 óculos
🕶️ óculos escuros
👔 gravata camisa
👕 camiseta
👖 calça jeans
👗 vestido
👟 tênis
👠 salto alto
👑 coroa rei rainha
🎩 cartola
💍 anel aliança casamento
💼 maleta trabalho
✉️ envelope carta
📧 email
📦 caixa pacote entrega
📝 anotação memorando
📄 documento página
📅 calendário data
📆 calendário
📌 alfinete fixar
📎 clipe anexo
✂️ tesoura
🖊️ caneta
✏️ lápis
📚 livros estudo
📖 livro aberto
🔒 cadeado fechado
🔓 cadeado aberto
🔔 sino notificação
📣 megafone
⏰ despertador
⏳ ampulheta
🧪 tubo de ensaio
🪴 vaso planta`,
  ],
  [
    "flags",
    "Bandeiras",
    "🏳️",
    `🇧🇷 brasil bandeira
🇵🇹 portugal bandeira
🇦🇴 angola bandeira
🇲🇿 moçambique bandeira
🇦🇷 argentina bandeira
🇺🇾 uruguai bandeira
🇵🇾 paraguai bandeira
🇨🇱 chile bandeira
🇨🇴 colômbia bandeira
🇲🇽 méxico bandeira
🇺🇸 estados unidos eua bandeira
🇨🇦 canadá bandeira
🇬🇧 reino unido inglaterra bandeira
🇫🇷 frança bandeira
🇩🇪 alemanha bandeira
🇮🇹 itália bandeira
🇪🇸 espanha bandeira
🇯🇵 japão bandeira
🇨🇳 china bandeira
🇰🇷 coreia do sul bandeira
🇮🇳 índia bandeira
🇿🇦 áfrica do sul bandeira
🏳️ bandeira branca
🏴 bandeira preta
🏁 bandeira quadriculada chegada
🚩 bandeira vermelha
🏳️‍🌈 arco-íris orgulho lgbt bandeira`,
  ],
];

export const EMOJI_CATEGORIES: EmojiCategory[] = RAW.map(([id, label, icon, lines]) => ({
  id,
  label,
  icon,
  items: lines.split("\n").map((line) => {
    const cut = line.indexOf(" ");
    return { emoji: line.slice(0, cut), keywords: line.slice(cut + 1) };
  }),
}));

export const normalize = (s: string) =>
  s
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .trim();

/** Busca por palavra-chave, sem acento e sem diferenciar maiúsculas; cada termo precisa casar. */
export function searchEmoji(query: string, limit = 120): string[] {
  const terms = normalize(query).split(/\s+/).filter(Boolean);
  if (!terms.length) return [];
  const out: string[] = [];
  for (const cat of EMOJI_CATEGORIES) {
    for (const item of cat.items) {
      const words = normalize(item.keywords).split(/\s+/);
      if (terms.every((t) => words.some((w) => w.startsWith(t)))) {
        out.push(item.emoji);
        if (out.length >= limit) return out;
      }
    }
  }
  return out;
}
