//! Emojis del selector, con palabras en español para buscarlos.
use crate::input::fold;

pub struct Group {
    pub name: &'static str,
    /// Uno por línea: el emoji y las palabras que lo describen.
    list: &'static str,
}

pub const GROUPS: &[Group] = &[
    Group { name: "Naturaleza", list: "🌱 brote planta semilla crecer
🌿 hierba hoja planta\n🍀 trebol suerte\n🌳 arbol fresno bosque\n🌲 pino arbol bosque\n🌴 palmera playa\n🌵 cactus desierto
🍁 hoja arce otoño\n🍂 hojas otoño\n🍃 hojas viento\n🪴 maceta planta\n🌾 trigo campo cosecha\n🌷 tulipan flor\n🌸 flor cerezo primavera
🌹 rosa flor amor\n🌻 girasol flor\n🌼 flor margarita\n🪻 flor jacinto lavanda\n🍄 seta hongo\n🪨 piedra roca\n🪵 madera tronco leña
🌍 mundo tierra planeta\n🌙 luna noche\n🌕 luna llena\n☀️ sol dia calor\n⭐ estrella favorito\n🌟 estrella brillo\n✨ brillo magia nuevo
⚡ rayo energia rapido\n🔥 fuego urgente caliente\n💧 gota agua\n🌊 ola mar agua\n🌈 arcoiris color\n☁️ nube tiempo\n🌧️ lluvia tiempo\n❄️ nieve frio invierno\n⛰️ montaña\n🏔️ montaña nieve\n🌋 volcan\n🏝️ isla playa vacaciones\n🏜️ desierto" },
    Group { name: "Animales", list: "🐶 perro mascota\n🐱 gato mascota\n🐭 raton\n🐹 hamster\n🐰 conejo\n🦊 zorro\n🐻 oso\n🐼 panda oso
🐨 koala\n🐯 tigre\n🦁 leon\n🐮 vaca\n🐷 cerdo\n🐸 rana\n🐵 mono\n🐔 gallina\n🐧 pinguino\n🐦 pajaro ave\n🦅 aguila ave\n🦉 buho lechuza noche
🦆 pato\n🐺 lobo\n🐴 caballo\n🦄 unicornio magia\n🐝 abeja miel\n🦋 mariposa\n🐛 oruga bicho error bug\n🐌 caracol lento\n🐞 mariquita bicho\n🐢 tortuga lento
🐍 serpiente python\n🦎 lagarto\n🐙 pulpo\n🦀 cangrejo rust\n🐠 pez\n🐬 delfin\n🐳 ballena docker\n🦈 tiburon\n🐘 elefante\n🦒 jirafa\n🦔 erizo\n🐿️ ardilla\n🐉 dragon\n🦖 dinosaurio" },
    Group { name: "Comida", list: "🍎 manzana fruta\n🍐 pera fruta\n🍊 naranja mandarina fruta\n🍋 limon fruta\n🍌 platano banana fruta\n🍉 sandia fruta
🍇 uvas fruta vino\n🍓 fresa fruta\n🫐 arandanos fruta\n🍒 cerezas fruta\n🍑 melocoton durazno fruta\n🥭 mango fruta\n🍍 piña fruta\n🥥 coco\n🥑 aguacate\n🍅 tomate
🥕 zanahoria\n🌽 maiz elote\n🌶️ chile picante\n🥦 brocoli verdura\n🧄 ajo\n🧅 cebolla\n🥔 patata papa\n🍞 pan\n🥐 cruasan pan desayuno\n🧀 queso\n🥚 huevo\n🍳 huevo cocina desayuno sarten
🥗 ensalada comida sana\n🍕 pizza\n🍔 hamburguesa\n🌮 taco\n🌯 burrito\n🍝 pasta espagueti\n🍜 sopa ramen fideos\n🍣 sushi\n🍚 arroz\n🍰 tarta pastel\n🎂 cumpleaños tarta pastel\n🍪 galleta\n🍫 chocolate
🍿 palomitas cine\n🍦 helado\n🍯 miel\n☕ cafe desayuno\n🍵 te\n🧃 zumo jugo\n🍷 vino\n🍺 cerveza\n🥤 refresco bebida\n🍽️ plato comida cena restaurante" },
    Group { name: "Trabajo", list: "📝 nota escribir apuntes\n📓 cuaderno diario\n📔 cuaderno\n📒 libreta cuentas\n📕 libro rojo\n📗 libro verde\n📘 libro azul\n📙 libro naranja\n📚 libros estudiar biblioteca
📖 libro leer lectura\n🔖 marcador\n📎 clip adjunto\n📌 chincheta fijar importante\n📍 lugar ubicacion\n📐 escuadra medir\n📏 regla medir\n✂️ tijeras cortar\n🖊️ boligrafo escribir\n✏️ lapiz escribir\n🖍️ cera color dibujar
📁 carpeta archivo\n🗂️ carpetas organizar archivo\n🗃️ fichero archivo\n📋 portapapeles lista\n📅 calendario fecha\n🗓️ calendario agenda\n📊 grafico barras datos\n📈 grafico subir crecer ventas\n📉 grafico bajar\n💼 maletin trabajo negocio
💻 ordenador portatil computadora programar\n🖥️ ordenador pantalla\n⌨️ teclado\n🖨️ impresora\n📱 telefono movil celular\n☎️ telefono llamada\n📧 correo email\n✉️ carta correo\n📬 buzon correo\n📦 paquete caja envio\n🔍 buscar lupa\n🔬 microscopio ciencia\n🔭 telescopio astronomia\n🧪 quimica experimento prueba\n🧬 adn biologia
💡 idea bombilla luz\n🧠 cerebro mente pensar\n⚙️ ajustes engranaje configuracion\n🔧 llave herramienta arreglar\n🔨 martillo construir\n🛠️ herramientas construir\n🧰 caja herramientas\n🔗 enlace cadena\n🔒 candado seguro privado\n🔑 llave clave contraseña\n🗑️ papelera basura\n🎓 graduacion estudios universidad\n🏫 escuela colegio\n🏢 oficina empresa\n🏦 banco dinero\n💰 dinero ahorro\n💵 dinero billete\n💳 tarjeta pago\n🧾 recibo factura\n🛒 compras carrito supermercado\n⚖️ balanza legal justicia" },
    Group { name: "Actividades", list: "⚽ futbol balon deporte\n🏀 baloncesto deporte\n🏈 futbol americano\n⚾ beisbol\n🎾 tenis\n🏐 voleibol\n🏓 ping pong\n🏸 badminton\n🥊 boxeo\n🏋️ pesas gimnasio ejercicio\n🧘 yoga meditar calma
🏃 correr ejercicio\n🚴 bicicleta ciclismo\n🏊 nadar natacion\n🧗 escalar\n⛷️ esqui\n🏄 surf\n🎯 objetivo meta diana\n🏆 trofeo premio ganar\n🥇 medalla oro primero\n🎮 videojuego mando jugar\n🕹️ videojuego\n🎲 dado juego azar\n♟️ ajedrez estrategia\n🧩 puzle rompecabezas
🎨 arte pintura diseño\n🎭 teatro\n🎬 cine pelicula claqueta\n📷 camara foto\n📸 camara foto\n🎥 video camara\n🎤 microfono cantar podcast\n🎧 auriculares musica\n🎵 musica nota\n🎸 guitarra musica\n🎹 piano musica\n🥁 bateria musica\n🎻 violin musica\n🎁 regalo cumpleaños\n🎈 globo fiesta\n🎉 fiesta celebrar\n🎄 navidad arbol\n🎃 halloween calabaza\n🕯️ vela\n🧵 hilo coser\n🧶 lana tejer" },
    Group { name: "Viajes", list: "🏠 casa hogar\n🏡 casa jardin\n🏗️ construccion obra\n🏭 fabrica\n🏥 hospital salud\n🏨 hotel\n⛪ iglesia\n🏰 castillo\n🏛️ museo historia\n⛺ tienda acampar\n🏕️ acampar camping\n🌆 ciudad\n🌃 noche ciudad\n🌉 puente\n🎡 noria feria
🚗 coche carro auto\n🚕 taxi\n🚌 autobus\n🚑 ambulancia\n🚒 bomberos\n🚚 camion mudanza\n🚜 tractor campo\n🏍️ moto\n🚲 bicicleta\n🛴 patinete\n🚆 tren\n🚇 metro\n✈️ avion vuelo viaje\n🚀 cohete lanzar proyecto\n🛸 ovni\n🚁 helicoptero\n⛵ velero barco\n🚢 barco crucero\n⚓ ancla puerto\n🗺️ mapa viaje\n🧭 brujula rumbo\n🧳 maleta viaje\n🎫 entrada billete\n🚦 semaforo" },
    Group { name: "Personas", list: "😀 feliz sonrisa\n😄 feliz risa\n😂 risa llorar\n🙂 sonrisa\n😉 guiño\n😍 enamorado amor\n🥰 cariño amor\n😎 gafas genial\n🤓 listo gafas\n🤔 pensar duda\n😴 dormir sueño\n😅 sudor nervios\n😢 triste llorar\n😭 llorar\n😡 enfado\n😱 susto miedo\n🤯 asombro cabeza\n🥳 fiesta celebrar\n😇 angel\n🤖 robot ia\n👻 fantasma\n💀 calavera\n👽 extraterrestre\n🤡 payaso
👋 hola saludo\n👍 bien pulgar ok\n👎 mal pulgar\n👏 aplauso\n🙌 celebrar manos\n🙏 gracias rezar por favor\n🤝 acuerdo trato reunion\n💪 fuerza musculo\n✍️ escribir mano\n👀 ojos mirar\n👤 persona perfil\n👥 equipo personas grupo\n👨‍👩‍👧 familia\n👶 bebe\n🧑‍💻 programar persona ordenador\n🧑‍🍳 cocinar chef\n🧑‍🎓 estudiante\n🧑‍🏫 profesor clase\n🧑‍🔬 cientifico\n🧑‍🎨 artista\n🧑‍🌾 granjero campo\n🕵️ detective investigar\n🧙 mago\n🦸 heroe" },
    Group { name: "Símbolos", list: "❤️ corazon amor rojo\n🧡 corazon naranja\n💛 corazon amarillo\n💚 corazon verde\n💙 corazon azul\n💜 corazon morado\n🖤 corazon negro\n🤍 corazon blanco\n💔 corazon roto\n✅ hecho listo si\n☑️ casilla hecho\n❌ no error cancelar\n❗ importante exclamacion\n❓ pregunta duda\n⚠️ aviso peligro cuidado\n🚫 prohibido\n⛔ prohibido alto\n💯 cien perfecto\n♻️ reciclar\n♾️ infinito
🔴 rojo circulo\n🟠 naranja circulo\n🟡 amarillo circulo\n🟢 verde circulo\n🔵 azul circulo\n🟣 morado circulo\n⚫ negro circulo\n⚪ blanco circulo\n🟥 rojo cuadrado\n🟧 naranja cuadrado\n🟨 amarillo cuadrado\n🟩 verde cuadrado\n🟦 azul cuadrado\n🟪 morado cuadrado\n🔔 campana aviso recordatorio\n🔕 silencio\n📣 megafono anuncio\n💬 mensaje chat conversacion\n💭 pensar sueño idea\n⏰ despertador alarma hora\n⏳ reloj arena esperar tiempo\n⌛ reloj arena tiempo\n🕐 reloj hora\n💎 diamante joya\n👑 corona rey\n🎗️ lazo\n🚩 bandera marca\n🏁 meta carrera bandera\n🏳️ bandera blanca\n🔮 bola cristal futuro\n🧿 amuleto\n🪄 varita magia\n🛡️ escudo proteger\n💣 bomba\n💊 pastilla medicina salud\n🩺 medico salud\n🧹 escoba limpiar\n🛏️ cama dormir\n🚿 ducha\n🪑 silla\n🚪 puerta" },
];

impl Group {
    pub fn items(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.list.lines().filter_map(|line| line.split_once(' '))
    }
}

/// Un solo emoji, y no texto que otro programa haya guardado en `icon`.
pub fn valid(text: &str) -> bool {
    use unicode_segmentation::UnicodeSegmentation;
    text.graphemes(true).count() == 1
        && text.chars().next().is_some_and(|c| {
            c as u32 >= 0x2190 && !c.is_alphanumeric() && !('\u{3000}'..='\u{303f}').contains(&c)
                || text.contains('\u{fe0f}')
        })
}

pub fn search(query: &str) -> Vec<&'static str> {
    let query = fold(query.trim());
    let mut found: Vec<(usize, &str)> = GROUPS
        .iter()
        .flat_map(Group::items)
        .filter_map(|(emoji, words)| {
            let at = fold(words)
                .split(' ')
                .position(|word| word.starts_with(&query))?;
            Some((at, emoji))
        })
        .collect();
    // Antes los que se llaman así que los que solo se relacionan.
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, emoji)| emoji).collect()
}

#[cfg(test)]
mod tests {
    use super::{GROUPS, Group, search, valid};
    use std::collections::HashSet;

    #[test]
    fn every_entry_is_one_emoji_with_words() {
        let mut seen = HashSet::new();
        for (emoji, words) in GROUPS.iter().flat_map(Group::items) {
            assert!(valid(emoji), "{emoji}");
            assert!(!words.is_empty() && seen.insert(emoji), "{emoji} repetido");
        }
        assert!(seen.len() > 300, "{}", seen.len());
        for text in ["", "a", "LiStar", "🌱🌱", "1"] {
            assert!(!valid(text), "{text}");
        }
    }

    #[test]
    fn search_puts_the_best_name_first() {
        assert_eq!(search("Árbol")[0], "🌳");
        assert!(search("perro").contains(&"🐶"));
        assert!(search("zzz").is_empty());
    }
}
