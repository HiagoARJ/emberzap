// Dados do seletor de emoji, em pt-BR. Este módulo é grande e só é carregado sob demanda
// (`import()` em `emoji.ts`), pré-aquecido no ócio depois que o app abre.
//
// Uma linha por emoji: `<emoji>[*] <nome>[; palavras extras]`.
//   `*` = aceita tom de pele (o seletor de tom abre com clique longo ou botão direito).
// As bandeiras de países são geradas de `FLAG_REGIONS` com os nomes de `Intl.DisplayNames`.

export type EmojiGroupId = "smileys" | "people" | "animals" | "food" | "activities" | "travel" | "objects" | "symbols" | "flags";

export const EMOJI_GROUPS: readonly (readonly [EmojiGroupId, string, string])[] = [
  [
    "smileys",
    "Smileys e emoções",
    `😀 rosto sorridente; feliz alegre
😃 rosto sorridente com olhos grandes; feliz alegre
😄 rosto sorridente com olhos sorridentes; feliz rindo
😁 rosto radiante com olhos sorridentes; sorrisão dentes
😆 rosto sorridente com olhos fechados; rindo gargalhada
😅 rosto sorridente com gota de suor; nervoso rindo ufa
🤣 rolando no chão de rir; gargalhada kkk
😂 rosto chorando de rir; lágrimas risada kkk
🙂 rosto levemente sorridente; sorriso
🙃 rosto de cabeça para baixo; ironia
🫠 rosto derretendo; calor vergonha
😉 rosto piscando; piscadinha
😊 rosto sorridente com olhos sorridentes e bochechas rosadas; fofo corado
😇 rosto sorridente com auréola; anjo inocente
🥰 rosto sorridente com corações; apaixonado amor
😍 rosto sorridente com olhos de coração; apaixonado amor
🤩 rosto deslumbrado; estrelas
😘 rosto mandando um beijo; beijo coração
😗 rosto beijando; beijo
☺️ rosto sorridente; feliz
😚 rosto beijando com olhos fechados; beijo
😙 rosto beijando com olhos sorridentes; beijo
🥲 rosto sorridente com lágrima; emocionado
😋 rosto saboreando comida; delícia gostoso língua
😛 rosto mostrando a língua; língua
😜 rosto piscando e mostrando a língua; brincadeira
🤪 rosto bobo; maluco doido
😝 rosto com olhos fechados e língua para fora; língua
🤑 rosto com cifrões; dinheiro rico
🤗 rosto abraçando; abraço
🤭 rosto com a mão sobre a boca; ops risadinha
🫢 rosto com olhos abertos e mão sobre a boca; surpreso
🫣 rosto espiando; vergonha medo
🤫 rosto pedindo silêncio; segredo psiu
🤔 rosto pensativo; pensando hmm dúvida
🫡 rosto fazendo continência; saudação sim senhor
🤐 rosto com boca de zíper; calado segredo
🤨 rosto com sobrancelha levantada; desconfiado
😐 rosto neutro; sem expressão
😑 rosto sem expressão; inexpressivo
😶 rosto sem boca; calado
🫥 rosto pontilhado; invisível sumir
😶‍🌫️ rosto nas nuvens; confuso névoa
😏 rosto com sorriso maroto; malicioso
😒 rosto aborrecido; entediado descontente
🙄 rosto revirando os olhos; tédio
😬 rosto fazendo careta; constrangido
😮‍💨 rosto exalando; suspiro alívio
🤥 rosto de mentiroso; pinóquio mentira
🫨 rosto tremendo; chocado
😌 rosto aliviado; tranquilo
😔 rosto pensativo; triste
😪 rosto sonolento; sono
🤤 rosto babando; baba
😴 rosto dormindo; sono zzz
😷 rosto com máscara médica; doente
🤒 rosto com termômetro; febre doente
🤕 rosto com atadura na cabeça; machucado
🤢 rosto nauseado; enjoado
🤮 rosto vomitando; vômito
🤧 rosto espirrando; gripe espirro
🥵 rosto com calor; quente
🥶 rosto congelado; frio gelado
🥴 rosto embriagado; tonto bêbado
😵 rosto com olhos em x; tonto atordoado
😵‍💫 rosto com olhos em espiral; tonto hipnotizado
🤯 cabeça explodindo; chocado mente explodindo
🤠 rosto com chapéu de caubói; caubói
🥳 rosto festivo; festa comemoração aniversário
🥸 rosto disfarçado; disfarce óculos bigode
😎 rosto sorridente com óculos escuros; legal
🤓 rosto de nerd; óculos
🧐 rosto com monóculo; analisando
😕 rosto confuso; confuso
🫤 rosto com boca diagonal; cético
😟 rosto preocupado; preocupação
🙁 rosto levemente franzido; triste
☹️ rosto franzido; triste
😮 rosto com boca aberta; surpreso uau
😯 rosto surpreso; espantado
😲 rosto espantado; chocado
😳 rosto envergonhado; corado
🥺 rosto suplicante; pidão por favor
🥹 rosto segurando as lágrimas; emocionado
😦 rosto franzido com boca aberta; assustado
😧 rosto angustiado; angústia
😨 rosto amedrontado; medo
😰 rosto ansioso com gota de suor; ansiedade
😥 rosto triste mas aliviado; ufa
😢 rosto chorando; lágrima triste
😭 rosto chorando muito; berrando choro
😱 rosto gritando de medo; grito pânico
😖 rosto perplexo; frustrado
😣 rosto perseverante; esforço
😞 rosto decepcionado; decepção
😓 rosto cabisbaixo com gota de suor; cansado
😩 rosto exausto; cansado
😫 rosto cansado; exausto
🥱 rosto bocejando; sono tédio
😤 rosto bufando; triunfo raiva
😡 rosto furioso; raiva bravo
😠 rosto zangado; irritado bravo
🤬 rosto com símbolos sobre a boca; palavrão xingando
😈 rosto sorridente com chifres; diabinho
👿 rosto zangado com chifres; diabinho bravo
💀 caveira; morri
☠️ caveira e ossos cruzados; perigo pirata
💩 cocô; merda
🤡 rosto de palhaço; palhaço
👹 ogro; monstro japonês
👺 goblin; tengu
👻 fantasma; boo
👽 alienígena; et
👾 monstro alienígena; jogo arcade
🤖 robô; máquina
😺 gato sorrindo; gato
😸 gato sorrindo com olhos sorridentes; gato
😹 gato chorando de rir; gato
😻 gato sorridente com olhos de coração; gato apaixonado
😼 gato com sorriso irônico; gato
😽 gato beijando; gato
🙀 gato desolado; gato surpreso
😿 gato chorando; gato triste
😾 gato zangado; gato bravo
🙈 macaco que não vê nada; vergonha
🙉 macaco que não ouve nada; macaco
🙊 macaco que não fala nada; macaco segredo
💌 carta de amor; amor
💘 coração com flecha; cupido amor
💝 coração com fita; presente amor
💖 coração brilhante; amor
💗 coração crescendo; amor
💓 coração batendo; amor
💞 corações girando; amor
💕 dois corações; amor
💟 decoração de coração; amor
❣️ exclamação em coração; amor
💔 coração partido; tristeza término
❤️‍🔥 coração em chamas; paixão
❤️‍🩹 coração curado; recuperação
❤️ coração vermelho; amor
🩷 coração rosa; amor
🧡 coração laranja; amor
💛 coração amarelo; amor amizade
💚 coração verde; amor
💙 coração azul; amor
🩵 coração azul-claro; amor
💜 coração roxo; amor
🤎 coração marrom; amor
🖤 coração preto; amor luto
🩶 coração cinza; amor
🤍 coração branco; amor paz
💋 marca de beijo; beijo batom
💯 cem pontos; perfeito nota cem
💢 símbolo de raiva; raiva
💥 colisão; explosão bum
💫 tontura; estrela
💦 gotas de suor; água respingo
💨 saindo correndo; vento rápido
🕳️ buraco; buraco
💬 balão de fala; conversa mensagem
👁️‍🗨️ olho no balão de fala; testemunha
🗨️ balão de fala à esquerda; conversa
🗯️ balão de raiva à direita; grito
💭 balão de pensamento; pensando
💤 zzz; sono dormindo`,
  ],
  [
    "people",
    "Pessoas",
    `👋* mão acenando; tchau oi olá
🤚* dorso da mão levantado; mão
🖐️* mão aberta com os dedos separados; mão cinco
✋* mão levantada; pare toca aqui
🖖* saudação vulcana; spock
🫱* mão para a direita; mão
🫲* mão para a esquerda; mão
🫳* mão com a palma para baixo; mão
🫴* mão com a palma para cima; mão
🫷* mão empurrando para a esquerda; pare
🫸* mão empurrando para a direita; pare
👌* sinal de ok; perfeito ok
🤌* dedos juntos; italiano
🤏* mão beliscando; pouquinho
✌️* mão em v; paz vitória
🤞* dedos cruzados; sorte
🫰* mão com indicador e polegar cruzados; coração dinheiro
🤟* gesto de te amo; amor
🤘* sinal de chifres; rock
🤙* sinal me liga; hang loose telefone
👈* dorso da mão com indicador apontando para a esquerda; esquerda
👉* dorso da mão com indicador apontando para a direita; direita
👆* dorso da mão com indicador apontando para cima; cima
🖕* dedo do meio; ofensa
👇* dorso da mão com indicador apontando para baixo; baixo
☝️* indicador apontando para cima; um atenção
🫵* indicador apontando para você; você
👍* polegar para cima; joinha legal positivo curti sim like
👎* polegar para baixo; negativo não deslike
✊* punho levantado; força luta
👊* punho fechado; soco
🤛* punho para a esquerda; soquinho
🤜* punho para a direita; soquinho
👏* mãos aplaudindo; palmas aplausos parabéns
🙌* mãos levantadas; comemoração aleluia
🫶* mãos formando coração; amor
👐* mãos abertas; abraço
🤲* palmas unidas para cima; oração pedido
🤝 aperto de mãos; acordo negócio
🙏* mãos juntas; por favor obrigado reza amém
✍️* mão escrevendo; escrever
💅* esmalte de unha; unhas manicure
🤳* selfie; foto celular
💪* bíceps; forte músculo braço
🦾 braço mecânico; prótese
🦿 perna mecânica; prótese
🦵* perna; chute
🦶* pé; pisar
👂* orelha; ouvir
🦻* orelha com aparelho auditivo; surdez
👃* nariz; cheiro
🧠 cérebro; inteligente mente
🫀 coração humano; órgão
🫁 pulmões; respirar
🦷 dente; dentista
🦴 osso; esqueleto
👀 olhos; olhando
👁️ olho; ver
👅 língua; lamber
👄 boca; lábios
🫦 mordendo o lábio; nervoso flerte
👶* bebê; neném
🧒* criança; filho
👦* menino; garoto
👧* menina; garota
🧑* pessoa; adulto
👱* pessoa loira; cabelo loiro
👨* homem; adulto
🧔* pessoa barbuda; barba
🧔‍♂️* homem barbudo; barba
🧔‍♀️* mulher barbuda; barba
👨‍🦰* homem ruivo; cabelo vermelho
👨‍🦱* homem de cabelo cacheado; cachos
👨‍🦳* homem de cabelo branco; idoso
👨‍🦲* homem careca; careca
👩* mulher; adulta
👩‍🦰* mulher ruiva; cabelo vermelho
👩‍🦱* mulher de cabelo cacheado; cachos
👩‍🦳* mulher de cabelo branco; idosa
👩‍🦲* mulher careca; careca
👱‍♀️* mulher loira; cabelo loiro
👱‍♂️* homem loiro; cabelo loiro
🧓* idoso; velho
👴* homem idoso; vovô avô
👵* mulher idosa; vovó avó
🙍* pessoa franzindo a sobrancelha; chateado
🙍‍♂️* homem franzindo a sobrancelha; chateado
🙍‍♀️* mulher franzindo a sobrancelha; chateada
🙎* pessoa fazendo bico; emburrado
🙎‍♂️* homem fazendo bico; emburrado
🙎‍♀️* mulher fazendo bico; emburrada
🙅* pessoa fazendo gesto de não; proibido não
🙅‍♂️* homem fazendo gesto de não; proibido não
🙅‍♀️* mulher fazendo gesto de não; proibido não
🙆* pessoa fazendo gesto de ok; ok
🙆‍♂️* homem fazendo gesto de ok; ok
🙆‍♀️* mulher fazendo gesto de ok; ok
💁* pessoa com a palma virada para cima; informação
💁‍♂️* homem com a palma virada para cima; informação
💁‍♀️* mulher com a palma virada para cima; informação
🙋* pessoa levantando a mão; eu pergunta
🙋‍♂️* homem levantando a mão; eu
🙋‍♀️* mulher levantando a mão; eu
🧏* pessoa surda; surdez
🧏‍♂️* homem surdo; surdez
🧏‍♀️* mulher surda; surdez
🙇* pessoa fazendo reverência; desculpa
🙇‍♂️* homem fazendo reverência; desculpa
🙇‍♀️* mulher fazendo reverência; desculpa
🤦* pessoa com a mão no rosto; facepalm vergonha
🤦‍♂️* homem com a mão no rosto; facepalm
🤦‍♀️* mulher com a mão no rosto; facepalm
🤷* pessoa dando de ombros; sei lá tanto faz
🤷‍♂️* homem dando de ombros; sei lá
🤷‍♀️* mulher dando de ombros; sei lá
🧑‍⚕️* profissional de saúde; médico saúde
👨‍⚕️* homem profissional de saúde; médico
👩‍⚕️* mulher profissional de saúde; médica
🧑‍🎓* estudante; formatura
👨‍🎓* estudante homem; formatura
👩‍🎓* estudante mulher; formatura
🧑‍🏫* professor; aula escola
👨‍🏫* professor homem; aula
👩‍🏫* professora; aula
🧑‍⚖️* juiz; justiça
👨‍⚖️* juiz homem; justiça
👩‍⚖️* juíza; justiça
🧑‍🌾* agricultor; fazenda
👨‍🌾* agricultor homem; fazendeiro
👩‍🌾* agricultora; fazendeira
🧑‍🍳* cozinheiro; chef
👨‍🍳* cozinheiro homem; chef
👩‍🍳* cozinheira; chef
🧑‍🔧* mecânico; conserto
👨‍🔧* mecânico homem; conserto
👩‍🔧* mecânica; conserto
🧑‍🏭* operário; fábrica
👨‍🏭* operário homem; fábrica
👩‍🏭* operária; fábrica
🧑‍💼* funcionário de escritório; trabalho
👨‍💼* homem de escritório; trabalho
👩‍💼* mulher de escritório; trabalho
🧑‍🔬* cientista; ciência laboratório
👨‍🔬* cientista homem; ciência
👩‍🔬* cientista mulher; ciência
🧑‍💻* tecnólogo; programador computador
👨‍💻* tecnólogo homem; programador
👩‍💻* tecnóloga; programadora
🧑‍🎤* cantor; música
👨‍🎤* cantor homem; música
👩‍🎤* cantora; música
🧑‍🎨* artista; pintura
👨‍🎨* artista homem; pintor
👩‍🎨* artista mulher; pintora
🧑‍✈️* piloto; avião
👨‍✈️* piloto homem; avião
👩‍✈️* pilota; avião
🧑‍🚀* astronauta; espaço
👨‍🚀* astronauta homem; espaço
👩‍🚀* astronauta mulher; espaço
🧑‍🚒* bombeiro; fogo
👨‍🚒* bombeiro homem; fogo
👩‍🚒* bombeira; fogo
👮* policial; polícia
👮‍♂️* policial homem; polícia
👮‍♀️* policial mulher; polícia
🕵️* detetive; espião
🕵️‍♂️* detetive homem; espião
🕵️‍♀️* detetive mulher; espiã
💂* guarda; soldado
💂‍♂️* guarda homem; soldado
💂‍♀️* guarda mulher; soldada
🥷* ninja; luta
👷* trabalhador da construção civil; obra pedreiro
👷‍♂️* operário de construção; obra
👷‍♀️* operária de construção; obra
🫅* pessoa com coroa; realeza
🤴* príncipe; realeza
👸* princesa; realeza
👳* pessoa com turbante; turbante
👳‍♂️* homem com turbante; turbante
👳‍♀️* mulher com turbante; turbante
👲* homem com chapéu chinês; boné
🧕* mulher com lenço na cabeça; hijab
🤵* pessoa de smoking; casamento noivo
🤵‍♂️* homem de smoking; noivo
🤵‍♀️* mulher de smoking; casamento
👰* pessoa com véu; noiva casamento
👰‍♂️* homem com véu; casamento
👰‍♀️* mulher com véu; noiva casamento
🤰* mulher grávida; gravidez
🫃* homem grávido; gravidez
🫄* pessoa grávida; gravidez
🤱* amamentando; bebê mãe
👩‍🍼* mulher alimentando bebê; mamadeira
👨‍🍼* homem alimentando bebê; mamadeira
🧑‍🍼* pessoa alimentando bebê; mamadeira
👼* bebê anjo; anjo
🎅* papai noel; natal
🤶* mamãe noel; natal
🧑‍🎄* noel; natal
🦸* super-herói; herói
🦸‍♂️* super-herói homem; herói
🦸‍♀️* super-heroína; heroína
🦹* supervilão; vilão
🦹‍♂️* supervilão homem; vilão
🦹‍♀️* supervilã; vilã
🧙* mago; magia bruxo
🧙‍♂️* mago homem; bruxo
🧙‍♀️* maga; bruxa
🧚* fada; magia
🧚‍♂️* fada homem; magia
🧚‍♀️* fada mulher; magia
🧛* vampiro; drácula
🧛‍♂️* vampiro homem; drácula
🧛‍♀️* vampira; drácula
🧜* pessoa sereia; mar
🧜‍♂️* tritão; mar
🧜‍♀️* sereia; mar
🧝* elfo; fantasia
🧝‍♂️* elfo homem; fantasia
🧝‍♀️* elfa; fantasia
🧞 gênio; lâmpada mágica
🧞‍♂️ gênio homem; lâmpada mágica
🧞‍♀️ gênia; lâmpada mágica
🧟 zumbi; morto-vivo
🧟‍♂️ zumbi homem; morto-vivo
🧟‍♀️ zumbi mulher; morta-viva
🧌 troll; monstro
💆* pessoa recebendo massagem; massagem spa
💆‍♂️* homem recebendo massagem; massagem
💆‍♀️* mulher recebendo massagem; massagem
💇* pessoa cortando o cabelo; cabeleireiro
💇‍♂️* homem cortando o cabelo; barbeiro
💇‍♀️* mulher cortando o cabelo; cabeleireiro
🚶* pessoa andando; caminhar
🚶‍♂️* homem andando; caminhar
🚶‍♀️* mulher andando; caminhar
🧍* pessoa em pé; parado
🧎* pessoa ajoelhada; ajoelhar
🧑‍🦯* pessoa com bengala; cego
🧑‍🦼* pessoa em cadeira de rodas motorizada; acessibilidade
🧑‍🦽* pessoa em cadeira de rodas manual; acessibilidade
🏃* pessoa correndo; corrida
🏃‍♂️* homem correndo; corrida
🏃‍♀️* mulher correndo; corrida
💃* mulher dançando; dança
🕺* homem dançando; dança
🕴️* homem de terno levitando; flutuar
👯 pessoas com orelhas de coelho; festa dança
👯‍♂️ homens com orelhas de coelho; festa
👯‍♀️ mulheres com orelhas de coelho; festa
🧖* pessoa na sauna; spa
🧗* pessoa escalando; escalada
🤺 esgrimista; esgrima
🏇* corrida de cavalos; jóquei
⛷️ esquiador; esqui neve
🏂* praticante de snowboard; neve
🏌️* golfista; golfe
🏄* surfista; surfe praia
🚣* pessoa remando; barco
🏊* nadador; natação
⛹️* pessoa quicando bola; basquete
🏋️* levantador de peso; academia musculação
🚴* ciclista; bicicleta
🚵* ciclista de montanha; mountain bike
🤸* pessoa fazendo estrela; ginástica
🤼 lutadores; luta
🤽* pessoa jogando polo aquático; polo aquático
🤾* jogador de handebol; handebol
🤹* malabarista; malabares
🧘* pessoa na posição de lótus; ioga meditação
🛀* pessoa tomando banho; banheira
🛌* pessoa deitada na cama; dormir
🧑‍🤝‍🧑 pessoas de mãos dadas; amigos
👭 mulheres de mãos dadas; amigas
👫 homem e mulher de mãos dadas; casal
👬 homens de mãos dadas; amigos
💏 beijo; casal
💑 casal apaixonado; coração
👪 família; pais filhos
👨‍👩‍👦 família: homem, mulher e menino; família
👨‍👩‍👧 família: homem, mulher e menina; família
👨‍👩‍👧‍👦 família: homem, mulher, menina e menino; família
👩‍👩‍👦 família: mulher, mulher e menino; família
👨‍👨‍👦 família: homem, homem e menino; família
👩‍👦 família: mulher e menino; família
👨‍👧 família: homem e menina; família
🗣️ cabeça falando; falar
👤 silhueta de busto; pessoa
👥 silhuetas de bustos; pessoas
🫂 pessoas se abraçando; abraço
👣 pegadas; pés`,
  ],
  [
    "animals",
    "Animais e natureza",
    `🐵 rosto de macaco; macaco
🐒 macaco; macaco
🦍 gorila; macaco
🦧 orangotango; macaco
🐶 rosto de cachorro; cão cachorro
🐕 cachorro; cão
🦮 cão-guia; cachorro
🐕‍🦺 cão de serviço; cachorro
🐩 poodle; cachorro
🐺 lobo; lobo
🦊 raposa; raposa
🦝 guaxinim; guaxinim
🐱 rosto de gato; gato
🐈 gato; gato
🐈‍⬛ gato preto; gato
🦁 leão; leão
🐯 rosto de tigre; tigre
🐅 tigre; tigre
🐆 leopardo; onça
🐴 rosto de cavalo; cavalo
🫎 alce; alce
🫏 burro; jumento
🐎 cavalo; corrida
🦄 unicórnio; fantasia
🦓 zebra; zebra
🦌 cervo; veado
🦬 bisão; búfalo
🐮 rosto de vaca; vaca
🐂 boi; touro
🐃 búfalo-asiático; búfalo
🐄 vaca; vaca
🐷 rosto de porco; porco
🐖 porco; porco
🐗 javali; porco
🐽 focinho de porco; porco
🐏 carneiro; ovelha
🐑 ovelha; carneiro
🐐 cabra; bode
🐪 camelo; dromedário
🐫 camelo-bactriano; camelo
🦙 lhama; alpaca
🦒 girafa; girafa
🐘 elefante; elefante
🦣 mamute; elefante
🦏 rinoceronte; rinoceronte
🦛 hipopótamo; hipopótamo
🐭 rosto de rato; rato
🐁 camundongo; rato
🐀 ratazana; rato
🐹 hamster; hamster
🐰 rosto de coelho; coelho
🐇 coelho; coelho
🐿️ esquilo; esquilo
🦫 castor; castor
🦔 porco-espinho; ouriço
🦇 morcego; morcego
🐻 urso; urso
🐻‍❄️ urso-polar; urso
🐨 coala; coala
🐼 panda; panda
🦥 bicho-preguiça; preguiça
🦦 lontra; lontra
🦨 gambá; gambá
🦘 canguru; canguru
🦡 texugo; texugo
🐾 pegadas de animais; patas
🦃 peru; peru
🐔 galinha; galinha
🐓 galo; galo
🐣 pintinho saindo do ovo; pintinho
🐤 pintinho; pintinho
🐥 pintinho de frente; pintinho
🐦 pássaro; ave
🐦‍⬛ pássaro preto; corvo
🐧 pinguim; pinguim
🕊️ pomba; paz
🦅 águia; águia
🦆 pato; pato
🦢 cisne; cisne
🦉 coruja; coruja
🦤 dodô; ave
🪶 pena; pena
🦩 flamingo; flamingo
🦚 pavão; pavão
🦜 papagaio; arara
🪽 asa; voar
🪿 ganso; ganso
🐸 sapo; sapo
🐊 crocodilo; jacaré
🐢 tartaruga; tartaruga
🦎 lagartixa; lagarto
🐍 cobra; serpente
🐲 rosto de dragão; dragão
🐉 dragão; dragão
🦕 saurópode; dinossauro
🦖 tiranossauro rex; dinossauro
🐳 baleia esguichando água; baleia
🐋 baleia; baleia
🐬 golfinho; golfinho
🦭 foca; foca
🐟 peixe; peixe
🐠 peixe tropical; peixe
🐡 baiacu; peixe
🦈 tubarão; tubarão
🐙 polvo; polvo
🐚 concha espiral; concha
🪸 coral; mar
🪼 água-viva; mar
🐌 caramujo; caracol
🦋 borboleta; borboleta
🐛 lagarta; inseto
🐜 formiga; inseto
🐝 abelha; mel
🪲 besouro; inseto
🐞 joaninha; inseto
🦗 grilo; inseto
🪳 barata; inseto
🕷️ aranha; inseto
🕸️ teia de aranha; aranha
🦂 escorpião; escorpião
🦟 mosquito; pernilongo
🪰 mosca; inseto
🪱 minhoca; verme
🦠 micróbio; vírus bactéria
💐 buquê; flores
🌸 flor de cerejeira; flor
💮 flor branca; flor
🪷 lótus; flor
🏵️ roseta; flor
🌹 rosa; flor
🥀 flor murcha; triste
🌺 hibisco; flor
🌻 girassol; flor
🌼 flor desabrochando; flor
🌷 tulipa; flor
🪻 jacinto; flor
🌱 muda; planta broto
🪴 planta em vaso; planta
🌲 árvore conífera; pinheiro
🌳 árvore caducifólia; árvore
🌴 palmeira; coqueiro
🌵 cacto; deserto
🌾 feixe de arroz; trigo
🌿 erva; folha
☘️ trevo; irlanda
🍀 trevo de quatro folhas; sorte
🍁 folha de bordo; outono
🍂 folhas caídas; outono
🍃 folhas ao vento; vento
🪹 ninho vazio; ninho
🪺 ninho com ovos; ninho
🍄 cogumelo; fungo
🌑 lua nova; lua
🌒 lua crescente côncava; lua
🌓 quarto crescente; lua
🌔 lua crescente convexa; lua
🌕 lua cheia; lua
🌖 lua minguante convexa; lua
🌗 quarto minguante; lua
🌘 lua minguante côncava; lua
🌙 lua crescente; lua noite
🌚 rosto da lua nova; lua
🌛 rosto da lua no quarto crescente; lua
🌜 rosto da lua no quarto minguante; lua
🌝 rosto da lua cheia; lua
🌞 rosto do sol; sol
⭐ estrela; estrela
🌟 estrela brilhante; brilho
🌠 estrela cadente; desejo
☀️ sol; calor dia
⛅ sol atrás de nuvem; nublado
⛈️ nuvem com raio e chuva; tempestade
🌤️ sol atrás de nuvem pequena; tempo
🌥️ sol atrás de nuvem grande; nublado
🌦️ sol atrás de nuvem com chuva; chuva
🌧️ nuvem com chuva; chuva
🌨️ nuvem com neve; neve
🌩️ nuvem com raio; trovão
🌪️ tornado; furacão
🌫️ neblina; névoa
🌬️ rosto de vento; vento
🌀 ciclone; furacão
🌈 arco-íris; arco íris
☂️ guarda-chuva; chuva
☔ guarda-chuva com gotas de chuva; chuva
⚡ alta tensão; raio energia
❄️ floco de neve; neve frio
☃️ boneco de neve; neve
⛄ boneco de neve sem neve; neve
☄️ cometa; espaço
🔥 fogo; chama top
💧 gota; água
🌊 onda; mar praia
🌍 globo mostrando europa e áfrica; mundo terra
🌎 globo mostrando américas; mundo terra
🌏 globo mostrando ásia e oceania; mundo terra
🪐 planeta com anéis; saturno espaço`,
  ],
  [
    "food",
    "Comidas e bebidas",
    `🍇 uvas; fruta
🍈 melão; fruta
🍉 melancia; fruta
🍊 tangerina; laranja fruta
🍋 limão; fruta
🍋‍🟩 limão verde; fruta
🍌 banana; fruta
🍍 abacaxi; fruta
🥭 manga; fruta
🍎 maçã vermelha; fruta
🍏 maçã verde; fruta
🍐 pera; fruta
🍑 pêssego; fruta
🍒 cerejas; fruta
🍓 morango; fruta
🫐 mirtilos; fruta
🥝 kiwi; fruta
🍅 tomate; legume
🫒 azeitona; azeite
🥥 coco; fruta
🥑 abacate; fruta
🍆 berinjela; legume
🥔 batata; legume
🥕 cenoura; legume
🌽 milho; espiga
🌶️ pimenta; picante
🫑 pimentão; legume
🥒 pepino; legume
🥬 folha verde; alface couve
🥦 brócolis; legume
🧄 alho; tempero
🧅 cebola; tempero
🥜 amendoim; castanha
🫘 feijões; feijão
🌰 castanha; castanha
🫚 raiz de gengibre; gengibre
🫛 vagem de ervilha; ervilha
🍄‍🟫 cogumelo marrom; fungo
🍞 pão; pão
🥐 croissant; pão
🥖 baguete; pão francês
🫓 pão sírio; pão
🥨 pretzel; pão
🥯 bagel; pão
🥞 panquecas; café da manhã
🧇 waffle; café da manhã
🧀 queijo; queijo
🍖 carne no osso; churrasco
🍗 coxa de frango; frango
🥩 corte de carne; bife churrasco
🥓 bacon; bacon
🍔 hambúrguer; lanche
🍟 batata frita; fritas
🍕 pizza; pizza
🌭 cachorro-quente; lanche
🥪 sanduíche; lanche
🌮 taco; mexicano
🌯 burrito; mexicano
🫔 tamale; pamonha
🥙 pão sírio recheado; kebab
🧆 falafel; árabe
🥚 ovo; ovo
🍳 frigideira com ovo; ovo frito
🥘 paella; panela
🍲 panela de comida; ensopado feijoada
🫕 fondue; queijo
🥣 tigela com colher; cereal
🥗 salada verde; salada
🍿 pipoca; cinema
🧈 manteiga; manteiga
🧂 sal; tempero
🥫 comida enlatada; lata
🍱 marmita japonesa; bento
🍘 biscoito de arroz; japonês
🍙 bolinho de arroz; japonês
🍚 arroz cozido; arroz
🍛 arroz com curry; curry
🍜 tigela fumegante; lámen sopa
🍝 espaguete; macarrão
🍠 batata-doce assada; batata
🍢 oden; espetinho
🍣 sushi; japonês
🍤 camarão frito; camarão
🍥 bolinho de peixe; japonês
🥮 bolo lunar; bolo
🍡 dango; doce japonês
🥟 bolinho; pastel guioza
🥠 biscoito da sorte; sorte
🥡 caixa de comida chinesa; delivery
🦀 caranguejo; frutos do mar
🦞 lagosta; frutos do mar
🦐 camarão; frutos do mar
🦑 lula; frutos do mar
🦪 ostra; frutos do mar
🍦 sorvete de casquinha; sorvete
🍧 raspadinha; gelo
🍨 sorvete; sorvete
🍩 rosquinha; donut
🍪 biscoito; cookie
🎂 bolo de aniversário; aniversário parabéns
🍰 bolo de fatia; bolo
🧁 cupcake; bolinho
🥧 torta; torta
🍫 chocolate; chocolate
🍬 bala; doce
🍭 pirulito; doce
🍮 pudim; doce
🍯 pote de mel; mel
🍼 mamadeira; bebê
🥛 copo de leite; leite
☕ bebida quente; café chá
🫖 bule; chá
🍵 xícara sem alça; chá
🍶 saquê; japonês
🍾 garrafa com rolha estourando; champanhe festa
🍷 taça de vinho; vinho
🍸 taça de coquetel; drinque
🍹 bebida tropical; drinque caipirinha
🍺 caneca de cerveja; cerveja
🍻 canecas de cerveja brindando; brinde cerveja
🥂 taças brindando; brinde champanhe
🥃 copo; uísque
🫗 derramando líquido; derramar
🥤 copo com canudo; refrigerante
🧋 chá de bolhas; bubble tea
🧃 caixa de bebida; suco
🧉 mate; chimarrão
🧊 cubo de gelo; gelo
🥢 palitinhos; hashi
🍽️ garfo e faca com prato; refeição
🍴 garfo e faca; talheres
🥄 colher; talher
🔪 faca de cozinha; faca
🫙 pote; vidro
🏺 ânfora; vaso`,
  ],
  [
    "activities",
    "Atividades",
    `🎃 abóbora de halloween; halloween
🎄 árvore de natal; natal
🎆 fogos de artifício; ano novo
🎇 estrelinha; fogos
🧨 bombinha; fogos
✨ brilhos; brilho
🎈 balão; festa aniversário
🎉 cone de festa; festa confete comemoração parabéns
🎊 bola de confete; festa
🎋 árvore de tanabata; japão
🎍 decoração de pinheiro; japão
🎎 bonecas japonesas; japão
🎏 bandeira de carpas; japão
🎐 sino de vento; japão
🎑 cerimônia da lua; japão
🧧 envelope vermelho; dinheiro presente
🎀 laço de fita; laço
🎁 presente embrulhado; presente aniversário
🎗️ fita de lembrete; fita
🎟️ ingressos de entrada; ingresso
🎫 ingresso; bilhete
🎖️ medalha militar; condecoração
🏆 troféu; campeão
🏅 medalha esportiva; medalha
🥇 medalha de ouro; primeiro lugar
🥈 medalha de prata; segundo lugar
🥉 medalha de bronze; terceiro lugar
⚽ bola de futebol; futebol
⚾ bola de beisebol; beisebol
🥎 bola de softbol; softbol
🏀 basquete; bola
🏐 bola de vôlei; vôlei
🏈 bola de futebol americano; futebol americano
🏉 bola de rúgbi; rúgbi
🎾 tênis; bola
🥏 frisbee; disco
🎳 boliche; jogo
🏏 críquete; esporte
🏑 hóquei de campo; esporte
🏒 hóquei no gelo; esporte
🥍 lacrosse; esporte
🏓 pingue-pongue; tênis de mesa
🏸 badminton; peteca
🥊 luva de boxe; boxe
🥋 quimono de artes marciais; judô caratê
🥅 gol; trave
⛳ bandeira no buraco; golfe
⛸️ patins de gelo; patinação
🎣 vara de pescar; pesca
🤿 máscara de mergulho; mergulho
🎽 camisa de corrida; corrida
🎿 esquis; esqui
🛷 trenó; neve
🥌 pedra de curling; curling
🎯 no alvo; dardo alvo
🪀 ioiô; brinquedo
🪁 pipa; papagaio
🔫 pistola d'água; arminha
🎱 bola 8; sinuca
🔮 bola de cristal; futuro
🪄 varinha mágica; magia
🎮 videogame; controle jogo
🕹️ joystick; jogo
🎰 caça-níqueis; cassino
🎲 dado; jogo
🧩 peça de quebra-cabeça; quebra-cabeça
🧸 ursinho de pelúcia; brinquedo
🪅 piñata; festa
🪩 globo de espelhos; balada festa
🪆 boneca russa; matrioska
♠️ naipe de espadas; baralho
♥️ naipe de copas; baralho
♦️ naipe de ouros; baralho
♣️ naipe de paus; baralho
♟️ peão de xadrez; xadrez
🃏 curinga; baralho
🀄 peça de mahjong; jogo
🎴 cartas de flores; jogo
🎭 artes cênicas; teatro
🖼️ moldura com imagem; quadro
🎨 paleta de tintas; arte pintura
🧵 linha; costura
🪡 agulha de costura; costura
🧶 novelo; tricô
🪢 nó; corda`,
  ],
  [
    "travel",
    "Viagens e lugares",
    `🌐 globo com meridianos; internet
🗺️ mapa-múndi; mapa
🗾 mapa do japão; japão
🧭 bússola; direção
🏔️ montanha com neve; montanha
⛰️ montanha; montanha
🌋 vulcão; vulcão
🗻 monte fuji; montanha
🏕️ acampamento; camping
🏖️ praia com guarda-sol; praia férias
🏜️ deserto; deserto
🏝️ ilha deserta; ilha
🏞️ parque nacional; natureza
🏟️ estádio; futebol
🏛️ edifício clássico; museu
🏗️ construção; obra
🧱 tijolo; parede
🪨 pedra; rocha
🪵 madeira; tronco
🛖 cabana; casa
🏘️ casas; bairro
🏚️ casa abandonada; casa
🏠 casa; lar
🏡 casa com jardim; lar
🏢 edifício comercial; prédio escritório
🏣 correio japonês; correio
🏤 correio; correio
🏥 hospital; saúde
🏦 banco; dinheiro
🏨 hotel; hospedagem
🏩 motel; amor
🏪 loja de conveniência; loja
🏫 escola; aula
🏬 loja de departamentos; shopping
🏭 fábrica; indústria
🏯 castelo japonês; castelo
🏰 castelo; castelo
💒 casamento; igreja
🗼 torre de tóquio; torre
🗽 estátua da liberdade; nova york
⛪ igreja; religião
🕌 mesquita; religião
🛕 templo hindu; religião
🕍 sinagoga; religião
⛩️ santuário xintoísta; japão
🕋 caaba; religião
⛲ fonte; água
⛺ barraca; camping
🌁 neblina na cidade; névoa
🌃 noite estrelada; cidade
🏙️ paisagem urbana; cidade
🌄 nascer do sol nas montanhas; manhã
🌅 nascer do sol; manhã
🌆 cidade ao entardecer; tarde
🌇 pôr do sol; tarde
🌉 ponte à noite; ponte
♨️ fontes termais; quente
🎠 cavalo de carrossel; parque
🛝 escorregador; parquinho
🎡 roda-gigante; parque
🎢 montanha-russa; parque
💈 barbearia; barbeiro
🎪 circo; tenda
🚂 locomotiva; trem
🚃 vagão; trem
🚄 trem de alta velocidade; trem bala
🚅 trem-bala; trem
🚆 trem; trem
🚇 metrô; metrô
🚈 veículo leve sobre trilhos; vlt
🚉 estação; trem
🚊 bonde; trem
🚝 monotrilho; trem
🚞 trem de montanha; trem
🚋 vagão de bonde; bonde
🚌 ônibus; ônibus
🚍 ônibus se aproximando; ônibus
🚎 ônibus elétrico; ônibus
🚐 micro-ônibus; van
🚑 ambulância; emergência
🚒 caminhão de bombeiros; bombeiro
🚓 viatura policial; polícia
🚔 viatura policial se aproximando; polícia
🚕 táxi; táxi
🚖 táxi se aproximando; táxi
🚗 carro; automóvel
🚘 carro se aproximando; automóvel
🚙 utilitário esportivo; suv
🛻 picape; caminhonete
🚚 caminhão de entrega; caminhão
🚛 caminhão articulado; carreta
🚜 trator; fazenda
🏎️ carro de corrida; fórmula 1
🏍️ motocicleta; moto
🛵 scooter; moto
🦽 cadeira de rodas manual; acessibilidade
🦼 cadeira de rodas motorizada; acessibilidade
🛺 riquixá motorizado; tuk tuk
🚲 bicicleta; bike
🛴 patinete; patinete
🛹 skate; skate
🛼 patins; patins
🚏 ponto de ônibus; ônibus
🛣️ rodovia; estrada
🛤️ ferrovia; trilhos
🛢️ barril de petróleo; óleo
⛽ bomba de combustível; posto gasolina
🛞 roda; pneu
🚨 sirene; emergência alerta
🚥 semáforo horizontal; sinal
🚦 semáforo vertical; sinal
🛑 placa de pare; pare
🚧 em construção; obras
⚓ âncora; navio
🛟 boia salva-vidas; boia
⛵ veleiro; barco
🛶 canoa; barco
🚤 lancha; barco
🛳️ navio de passageiros; cruzeiro
⛴️ balsa; barco
🛥️ barco a motor; barco
🚢 navio; navio
✈️ avião; viagem voo
🛩️ avião pequeno; avião
🛫 avião decolando; decolagem
🛬 avião aterrissando; pouso
🪂 paraquedas; salto
💺 assento; poltrona
🚁 helicóptero; helicóptero
🚟 trem suspenso; trem
🚠 bondinho; teleférico
🚡 teleférico; bondinho
🛰️ satélite; espaço
🚀 foguete; espaço lançamento
🛸 disco voador; ovni
🛎️ campainha de hotel; sino
🧳 bagagem; mala viagem
⌛ ampulheta; tempo
⏳ ampulheta com areia escorrendo; tempo espera
⌚ relógio de pulso; relógio
⏰ despertador; alarme
⏱️ cronômetro; tempo
⏲️ timer; tempo
🕰️ relógio de lareira; relógio
🕛 doze horas; relógio
🕐 uma hora; relógio
🕑 duas horas; relógio
🕒 três horas; relógio
🕓 quatro horas; relógio
🕔 cinco horas; relógio
🕕 seis horas; relógio
🕖 sete horas; relógio
🕗 oito horas; relógio
🕘 nove horas; relógio
🕙 dez horas; relógio
🕚 onze horas; relógio`,
  ],
  [
    "objects",
    "Objetos",
    `👓 óculos; óculos
🕶️ óculos escuros; óculos sol
🥽 óculos de proteção; óculos
🥼 jaleco; laboratório
🦺 colete de segurança; colete
👔 gravata; camisa
👕 camiseta; roupa
👖 calça jeans; roupa
🧣 cachecol; frio
🧤 luvas; frio
🧥 casaco; frio
🧦 meias; roupa
👗 vestido; roupa
👘 quimono; roupa
🥻 sári; roupa
🩱 maiô; praia
🩲 cueca; roupa
🩳 shorts; bermuda
👙 biquíni; praia
👚 roupas femininas; blusa
🪭 leque; calor
👛 porta-moedas; carteira
👜 bolsa; bolsa
👝 bolsinha; bolsa
🛍️ sacolas de compras; compras
🎒 mochila; escola
🩴 sandália de dedo; chinelo
👞 sapato masculino; sapato
👟 tênis de corrida; tênis
🥾 bota de trilha; bota
🥿 sapatilha; sapato
👠 sapato de salto alto; salto
👡 sandália feminina; sandália
🩰 sapatilhas de balé; balé
👢 bota feminina; bota
🪮 pente; cabelo
👑 coroa; rei rainha
👒 chapéu feminino; chapéu
🎩 cartola; chapéu
🎓 capelo de formatura; formatura
🧢 boné; chapéu
🪖 capacete militar; capacete
⛑️ capacete de resgate; capacete
📿 terço; religião
💄 batom; maquiagem
💍 anel; aliança casamento
💎 pedra preciosa; diamante joia
🔇 alto-falante desativado; mudo
🔈 alto-falante com volume baixo; som
🔉 alto-falante com volume médio; som
🔊 alto-falante com volume alto; som
📢 alto-falante; anúncio
📣 megafone; anúncio
📯 trompa postal; corneta
🔔 sino; notificação
🔕 sino silenciado; silêncio
🎼 partitura; música
🎵 nota musical; música
🎶 notas musicais; música
🎙️ microfone de estúdio; podcast
🎚️ controle deslizante de nível; som
🎛️ botões de controle; som
🎤 microfone; cantar karaokê
🎧 fone de ouvido; música
📻 rádio; música
🎷 saxofone; música
🪗 acordeão; sanfona
🎸 guitarra; violão
🎹 teclado musical; piano
🎺 trompete; música
🎻 violino; música
🪕 banjo; música
🥁 tambor; bateria
🪘 tambor longo; atabaque
🪇 maracas; música
🪈 flauta; música
📱 celular; telefone
📲 celular com seta; ligar
☎️ telefone; telefone fixo
📞 fone do telefone; ligação
📟 pager; bipe
📠 fax; fax
🔋 pilha; bateria
🪫 pilha fraca; bateria
🔌 tomada elétrica; plugue
💻 laptop; notebook computador
🖥️ computador de mesa; monitor
🖨️ impressora; imprimir
⌨️ teclado; digitar
🖱️ mouse de computador; mouse
🖲️ trackball; mouse
💽 minidisc; disco
💾 disquete; salvar
💿 disco óptico; cd
📀 dvd; disco
🧮 ábaco; contas
🎥 câmera de cinema; filme
🎞️ quadros de filme; cinema
📽️ projetor de filme; cinema
🎬 claquete; cinema filme
📺 televisão; tv
📷 câmera; foto
📸 câmera com flash; foto
📹 câmera de vídeo; filmadora
📼 videocassete; fita
🔍 lupa para a esquerda; busca pesquisar
🔎 lupa para a direita; busca pesquisar
🕯️ vela; luz
💡 lâmpada; ideia
🔦 lanterna; luz
🏮 lanterna vermelha de papel; japão
🪔 lamparina; luz
📔 caderno com capa decorada; caderno
📕 livro fechado; livro
📖 livro aberto; leitura
📗 livro verde; livro
📘 livro azul; livro
📙 livro laranja; livro
📚 livros; estudo
📓 caderno; anotações
📒 livro de registros; caderno
📃 página dobrada; documento
📜 pergaminho; documento
📄 página voltada para cima; documento
📰 jornal; notícia
🗞️ jornal enrolado; notícia
📑 marcadores de página; marcador
🔖 marcador; favorito
🏷️ etiqueta; preço
💰 saco de dinheiro; dinheiro
🪙 moeda; dinheiro
💴 nota de iene; dinheiro
💵 nota de dólar; dinheiro
💶 nota de euro; dinheiro
💷 nota de libra; dinheiro
💸 dinheiro com asas; gasto
💳 cartão de crédito; pagamento
🧾 recibo; nota fiscal
💹 gráfico subindo com iene; mercado
✉️ envelope; carta
📧 e-mail; email
📨 envelope chegando; carta
📩 envelope com seta; enviar
📤 caixa de saída; enviar
📥 caixa de entrada; receber
📦 pacote; caixa entrega
📫 caixa de correio fechada com bandeira levantada; correio
📪 caixa de correio fechada com bandeira abaixada; correio
📬 caixa de correio aberta com bandeira levantada; correio
📭 caixa de correio aberta com bandeira abaixada; correio
📮 caixa de correio; correio
🗳️ urna com cédula; eleição voto
✏️ lápis; escrever
✒️ caneta-tinteiro preta; escrever
🖋️ caneta-tinteiro; escrever
🖊️ caneta; escrever
🖌️ pincel; pintura
🖍️ giz de cera; desenho
📝 memorando; anotação
💼 pasta; trabalho
📁 pasta de arquivos; arquivo
📂 pasta de arquivos aberta; arquivo
🗂️ divisores de pastas; arquivo
📅 calendário; data
📆 calendário de folhas destacáveis; data
🗒️ bloco de notas espiral; anotação
🗓️ calendário espiral; data
📇 fichário; contatos
📈 gráfico subindo; crescimento
📉 gráfico descendo; queda
📊 gráfico de barras; estatística
📋 prancheta; lista
📌 tachinha; fixar
📍 tachinha redonda; local
📎 clipe de papel; anexo
🖇️ clipes de papel unidos; anexo
📏 régua; medir
📐 esquadro; medir
✂️ tesoura; cortar
🗃️ caixa de arquivos; arquivo
🗄️ arquivo; gaveta
🗑️ lixeira; lixo
🔒 cadeado; trancado
🔓 cadeado aberto; destrancado
🔏 cadeado com caneta; privado
🔐 cadeado com chave; seguro
🔑 chave; senha
🗝️ chave antiga; chave
🔨 martelo; ferramenta
🪓 machado; ferramenta
⛏️ picareta; ferramenta
⚒️ martelo e picareta; ferramenta
🛠️ martelo e chave inglesa; ferramenta
🗡️ adaga; faca
⚔️ espadas cruzadas; luta
💣 bomba; explosão
🪃 bumerangue; volta
🏹 arco e flecha; arco
🛡️ escudo; proteção
🪚 serrote; ferramenta
🔧 chave inglesa; ferramenta
🪛 chave de fenda; ferramenta
🔩 porca e parafuso; parafuso
⚙️ engrenagem; configuração
🗜️ compressão; prensa
⚖️ balança; justiça
🦯 bengala; cego
🔗 corrente; link
⛓️‍💥 corrente quebrada; liberdade
⛓️ correntes; corrente
🪝 gancho; gancho
🧰 caixa de ferramentas; ferramenta
🧲 ímã; atração
🪜 escada; subir
⚗️ alambique; química
🧪 tubo de ensaio; química laboratório
🧫 placa de petri; biologia
🧬 dna; genética
🔬 microscópio; ciência
🔭 telescópio; espaço
📡 antena parabólica; satélite
💉 seringa; vacina injeção
🩸 gota de sangue; sangue
💊 pílula; remédio
🩹 curativo; band-aid
🩼 muleta; acessibilidade
🩺 estetoscópio; médico
🩻 raio x; exame
🚪 porta; entrada
🛗 elevador; subir
🪞 espelho; reflexo
🪟 janela; vidro
🛏️ cama; dormir
🛋️ sofá e luminária; sala
🪑 cadeira; sentar
🚽 vaso sanitário; banheiro
🪠 desentupidor; banheiro
🚿 chuveiro; banho
🛁 banheira; banho
🪤 ratoeira; armadilha
🪒 lâmina de barbear; barbear
🧴 frasco de loção; creme
🧷 alfinete de segurança; alfinete
🧹 vassoura; limpeza
🧺 cesta; roupa
🧻 rolo de papel; papel higiênico
🪣 balde; limpeza
🧼 sabonete; limpeza
🫧 bolhas; sabão
🪥 escova de dentes; dentes
🧽 esponja; limpeza
🧯 extintor de incêndio; fogo
🛒 carrinho de compras; mercado
🚬 cigarro; fumar
⚰️ caixão; morte
🪦 lápide; morte
⚱️ urna funerária; morte
🧿 olho grego; amuleto proteção
🪬 hamsá; amuleto
🗿 moai; estátua
🪧 cartaz; protesto
🪪 carteira de identidade; documento`,
  ],
  [
    "symbols",
    "Símbolos",
    `🏧 caixa eletrônico; banco
🚮 jogue o lixo no lixo; lixeira
🚰 água potável; água
♿ cadeira de rodas; acessibilidade
🚹 banheiro masculino; homem
🚺 banheiro feminino; mulher
🚻 banheiros; banheiro
🚼 símbolo de bebê; bebê
🚾 wc; banheiro
🛂 controle de passaportes; aeroporto
🛃 alfândega; aeroporto
🛄 restituição de bagagem; aeroporto
🛅 depósito de bagagem; aeroporto
⚠️ aviso; atenção cuidado
🚸 crianças atravessando; escola
⛔ entrada proibida; proibido
🚫 proibido; proibido
🚳 proibido bicicletas; proibido
🚭 proibido fumar; cigarro
🚯 proibido jogar lixo; lixo
🚱 água não potável; água
🚷 proibida a passagem de pedestres; proibido
📵 proibido o uso de celular; celular
🔞 proibido para menores de 18 anos; adulto
☢️ radioativo; radiação
☣️ risco biológico; perigo
⬆️ seta para cima; cima
↗️ seta para cima e para a direita; diagonal
➡️ seta para a direita; direita
↘️ seta para baixo e para a direita; diagonal
⬇️ seta para baixo; baixo
↙️ seta para baixo e para a esquerda; diagonal
⬅️ seta para a esquerda; esquerda
↖️ seta para cima e para a esquerda; diagonal
↕️ seta para cima e para baixo; vertical
↔️ seta para a esquerda e para a direita; horizontal
↩️ seta curva para a esquerda; voltar
↪️ seta curva para a direita; avançar
⤴️ seta curva para cima; cima
⤵️ seta curva para baixo; baixo
🔃 setas verticais no sentido horário; recarregar
🔄 setas no sentido anti-horário; atualizar
🔙 seta back; voltar
🔚 seta end; fim
🔛 seta on; ligado
🔜 seta soon; em breve
🔝 seta top; topo
🛐 local de culto; religião
⚛️ símbolo de átomo; ciência
🕉️ om; religião
✡️ estrela de davi; religião
☸️ roda do dharma; religião
☯️ yin yang; equilíbrio
✝️ cruz latina; religião
☦️ cruz ortodoxa; religião
☪️ estrela e lua crescente; religião
☮️ símbolo da paz; paz
🕎 menorá; religião
🔯 estrela de seis pontas; estrela
🪯 khanda; religião
♈ áries; signo
♉ touro; signo
♊ gêmeos; signo
♋ câncer; signo
♌ leão; signo
♍ virgem; signo
♎ libra; signo
♏ escorpião; signo
♐ sagitário; signo
♑ capricórnio; signo
♒ aquário; signo
♓ peixes; signo
⛎ ofiúco; signo
🔀 botão de reprodução aleatória; aleatório
🔁 botão de repetir; repetir
🔂 botão de repetir uma vez; repetir
▶️ botão reproduzir; play
⏩ botão avançar rápido; avançar
⏭️ botão próxima faixa; próxima
⏯️ botão reproduzir ou pausar; play pausa
◀️ botão voltar; voltar
⏪ botão retroceder rápido; voltar
⏮️ botão faixa anterior; anterior
🔼 botão para cima; cima
⏫ botão de avanço para cima; cima
🔽 botão para baixo; baixo
⏬ botão de avanço para baixo; baixo
⏸️ botão pausar; pausa
⏹️ botão parar; parar
⏺️ botão gravar; gravar
⏏️ botão ejetar; ejetar
🎦 cinema; filme
🔅 botão de diminuir brilho; brilho
🔆 botão de aumentar brilho; brilho
📶 barras de sinal; sinal
🛜 sem fio; wi-fi wifi
📳 modo de vibração; vibrar
📴 celular desligado; desligado
♀️ símbolo feminino; mulher
♂️ símbolo masculino; homem
⚧️ símbolo de transgênero; trans
✖️ sinal de multiplicação; vezes
➕ sinal de mais; mais
➖ sinal de menos; menos
➗ sinal de divisão; dividir
🟰 sinal de igual pesado; igual
♾️ infinito; infinito
‼️ dupla exclamação; exclamação
⁉️ exclamação com interrogação; pergunta
❓ ponto de interrogação vermelho; pergunta dúvida
❔ ponto de interrogação branco; pergunta
❕ ponto de exclamação branco; exclamação
❗ ponto de exclamação vermelho; exclamação importante
〰️ traço ondulado; onda
💱 câmbio de moeda; dinheiro
💲 cifrão pesado; dinheiro
⚕️ símbolo da medicina; saúde
♻️ símbolo de reciclagem; reciclar
⚜️ flor-de-lis; flor
🔱 emblema de tridente; tridente
📛 crachá; nome
🔰 símbolo japonês de principiante; iniciante
⭕ círculo grande; círculo
✅ marca de seleção; certo feito check
☑️ caixa de seleção marcada; check
✔️ marca de seleção pesada; certo
❌ xis; errado não
❎ botão de xis; errado
➰ laço; curva
➿ laço duplo; curva
〽️ marca de alternância; parte
✳️ asterisco de oito pontas; asterisco
✴️ estrela de oito pontas; estrela
❇️ brilho; brilho
©️ símbolo de copyright; direitos
®️ símbolo de marca registrada; registrado
™️ símbolo de marca comercial; marca
#️⃣ tecla #; hashtag
*️⃣ tecla *; asterisco
0️⃣ tecla 0; zero número
1️⃣ tecla 1; um número
2️⃣ tecla 2; dois número
3️⃣ tecla 3; três número
4️⃣ tecla 4; quatro número
5️⃣ tecla 5; cinco número
6️⃣ tecla 6; seis número
7️⃣ tecla 7; sete número
8️⃣ tecla 8; oito número
9️⃣ tecla 9; nove número
🔟 tecla 10; dez número
🔠 letras latinas maiúsculas; abc
🔡 letras latinas minúsculas; abc
🔢 números; 1234
🔣 símbolos; símbolo
🔤 letras latinas; abc
🅰️ botão a (tipo sanguíneo); letra
🆎 botão ab (tipo sanguíneo); letra
🅱️ botão b (tipo sanguíneo); letra
🆑 botão cl; letra
🆒 botão cool; legal
🆓 botão free; grátis
ℹ️ informações; info
🆔 botão id; identidade
Ⓜ️ m circulado; metrô
🆕 botão new; novo
🆖 botão ng; letra
🅾️ botão o (tipo sanguíneo); letra
🆗 botão ok; ok
🅿️ botão p; estacionamento
🆘 botão sos; socorro
🆙 botão up!; cima
🆚 botão vs; versus
🈁 botão japonês de "aqui"; japonês
🈂️ botão japonês de "taxa de serviço"; japonês
🈷️ botão japonês de "valor mensal"; japonês
🈶 botão japonês de "não gratuito"; japonês
🈯 botão japonês de "reservado"; japonês
🉐 botão japonês de "pechincha"; japonês
🈹 botão japonês de "desconto"; japonês
🈚 botão japonês de "gratuito"; japonês
🈲 botão japonês de "proibido"; japonês
🉑 botão japonês de "aceitável"; japonês
🈸 botão japonês de "aplicação"; japonês
🈴 botão japonês de "nota mínima"; japonês
🈳 botão japonês de "vago"; japonês
㊗️ botão japonês de "parabéns"; japonês
㊙️ botão japonês de "secreto"; japonês
🈺 botão japonês de "aberto para negócios"; japonês
🈵 botão japonês de "sem vagas"; japonês
🔴 círculo vermelho; vermelho
🟠 círculo laranja; laranja
🟡 círculo amarelo; amarelo
🟢 círculo verde; verde
🔵 círculo azul; azul
🟣 círculo roxo; roxo
🟤 círculo marrom; marrom
⚫ círculo preto; preto
⚪ círculo branco; branco
🟥 quadrado vermelho; vermelho
🟧 quadrado laranja; laranja
🟨 quadrado amarelo; amarelo
🟩 quadrado verde; verde
🟦 quadrado azul; azul
🟪 quadrado roxo; roxo
🟫 quadrado marrom; marrom
⬛ quadrado preto grande; preto
⬜ quadrado branco grande; branco
◼️ quadrado preto médio; preto
◻️ quadrado branco médio; branco
◾ quadrado preto médio menor; preto
◽ quadrado branco médio menor; branco
▪️ quadrado preto pequeno; preto
▫️ quadrado branco pequeno; branco
🔶 losango laranja grande; laranja
🔷 losango azul grande; azul
🔸 losango laranja pequeno; laranja
🔹 losango azul pequeno; azul
🔺 triângulo vermelho para cima; vermelho
🔻 triângulo vermelho para baixo; vermelho
💠 losango com um ponto; losango
🔘 botão de opção; rádio
🔳 botão quadrado branco; quadrado
🔲 botão quadrado preto; quadrado`,
  ],
];

/** Bandeiras que não são de país (vêm antes das de país, como no WhatsApp). */
export const SPECIAL_FLAGS = `🏁 bandeira quadriculada; chegada corrida
🚩 bandeira triangular; vermelha
🎌 bandeiras cruzadas; japão
🏴 bandeira preta; preta
🏳️ bandeira branca; paz rendição
🏳️‍🌈 bandeira do arco-íris; orgulho lgbt
🏳️‍⚧️ bandeira trans; orgulho
🏴‍☠️ bandeira pirata; pirata
🇺🇳 nações unidas; onu
🇪🇺 união europeia; europa
🏴󠁧󠁢󠁥󠁮󠁧󠁿 inglaterra; reino unido
🏴󠁧󠁢󠁳󠁣󠁴󠁿 escócia; reino unido
🏴󠁧󠁢󠁷󠁬󠁳󠁿 país de gales; reino unido`;

/** Países e territórios com bandeira (ISO 3166-1 alfa-2), em ordem alfabética do código. */
export const FLAG_REGIONS =
  "AC AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ " +
  "CA CC CD CF CG CH CI CK CL CM CN CO CP CR CU CV CW CX CY CZ DE DG DJ DK DM DO DZ EA EC EE EG EH ER ES ET FI FJ FK FM " +
  "FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU IC ID IE IL IM IN IO IQ IR IS IT JE " +
  "JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ " +
  "MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO " +
  "RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TA TC TD TF TG TH TJ TK TL TM TN TO TR TT TV " +
  "TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS XK YE YT ZA ZM ZW";
