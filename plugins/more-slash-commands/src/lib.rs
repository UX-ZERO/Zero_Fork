use std::{
   cell::{
      Cell,
      RefCell,
   },
   time::{
      SystemTime,
      UNIX_EPOCH,
   },
};

use sunbird::plugin::{
   commands::{
      declare,
      register,
      Argument,
      Command,
      Outcome,
      Parameter,
      ParameterKind,
      Value as CommandValue,
   },
   http::{
      fetch,
      Method as HttpMethod,
      Request as HttpRequest,
   },
   json::Value,
   types::Place,
};

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Tag)]
enum Hook {
   Coinflip,
   Randomnumber,
   Shipname,
   Wyr,
   Truth,
   Dare,
   Mood,
   Topic,
   Affirmation,
   Hug,
   Slap,
   Bonk,
   Highfive,
   Pat,
   Poke,
   Cuddle,
   Wave,
   Thank,
   Kiss,
   Boop,
   Bite,
   Dance,
   Cheer,
   Facepalm,
   Yeet,
   Compliment,
   Roast,
   Lenny,
   Shrug,
   Tableflip,
   Unflip,
   Kaomoji,
   Dissatisfaction,
   Smug,
   Happy,
   Crying,
   Angry,
   Anger,
   Joy,
   Blush,
   Confused,
   Sleeping,
   Laughing,
   Giving,
   Peace,
   Uwu,
   Comfy,
   Lovehappy,
   Loveee,
   Give,
   Lovegive,
   Music,
   Stars,
   Lovegiving,
   Joke,
   Fortune,
   Cat,
   Bunny,
   Horse,
   Fox,
   Nekos,
   Lowtiergod,
   Meme,
   Ping,
}

#[derive(sunbird_sdk::Settings)]
struct Options {
   #[setting(
      key = "externalMediaEnabled",
      title = "Enable remote images and reaction GIFs",
      description = "Allow cat, bunny, horse, fox, neko, meme, and social reaction commands to contact their image services. When disabled, text replies still work without fetched GIFs or images. /lowtiergod uses its built-in Tenor GIF list and remains available.",
      default = true
   )]
   external_media_enabled: bool,
}

struct MoreSlashCommands;

thread_local! {
   static COMMANDS: RefCell<Vec<Command>> = const { RefCell::new(Vec::new()) };
   static RNG_COUNTER: Cell<u64> = const { Cell::new(0x9E37_79B9_7F4A_7C15) };
}

fn parameter(
   name: &str,
   description: &str,
   kind: ParameterKind,
   required: bool,
) -> Parameter {
   Parameter {
      name: name.to_owned(),
      description: description.to_owned(),
      kind,
      required,
   }
}

fn add_simple_command(
   commands: &mut Vec<Command>,
   tag: Hook,
   name: &str,
   description: &str,
) -> Result<(), String> {
   let command = register(
      tag.into(),
      name.to_owned(),
      description.to_owned(),
      None,
   )
   .map_err(|_| format!("Could not register /{name}"))?;
   commands.push(command);
   Ok(())
}

fn add_command(
   commands: &mut Vec<Command>,
   tag: Hook,
   name: &str,
   description: &str,
   parameters: Vec<Parameter>,
) -> Result<(), String> {
   let command = declare(
      tag.into(),
      name.to_owned(),
      description.to_owned(),
      None,
      &parameters,
   )
   .map_err(|_| format!("Could not register /{name}"))?;
   commands.push(command);
   Ok(())
}

const KAOMOJI_TAGS: &[(Hook, &str)] = &[
   (Hook::Dissatisfaction, "dissatisfaction"),
   (Hook::Smug, "smug"),
   (Hook::Happy, "happy"),
   (Hook::Crying, "crying"),
   (Hook::Angry, "angry"),
   (Hook::Anger, "anger"),
   (Hook::Joy, "joy"),
   (Hook::Blush, "blush"),
   (Hook::Confused, "confused"),
   (Hook::Sleeping, "sleeping"),
   (Hook::Laughing, "laughing"),
   (Hook::Giving, "giving"),
   (Hook::Peace, "peace"),
   (Hook::Uwu, "uwu"),
   (Hook::Comfy, "comfy"),
   (Hook::Lovehappy, "lovehappy"),
   (Hook::Loveee, "loveee"),
   (Hook::Give, "give"),
   (Hook::Lovegive, "lovegive"),
   (Hook::Music, "music"),
   (Hook::Stars, "stars"),
   (Hook::Lovegiving, "lovegiving"),
];

const KAOMOJI: &[(&str, &str)] = &[
   ("dissatisfaction", "＞﹏＜"),
   ("smug", "ಠ_ಠ"),
   ("happy", "ヽ(´▽`)/"),
   ("crying", "ಥ_ಥ"),
   ("angry", "ヽ(｀Д´)ﾉ"),
   ("anger", "ヽ(ｏ`皿′ｏ)ﾉ"),
   ("joy", "<(￣︶￣)>"),
   ("blush", "૮ ˶ᵔ ᵕ ᵔ˶ ა"),
   ("confused", "(•ิ_•ิ)?"),
   ("sleeping", "(ᴗ_ᴗ)"),
   ("laughing", "o(≧▽≦)o"),
   ("giving", "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧"),
   ("peace", "✌(◕‿-)✌"),
   ("uwu", "(>⩊<)"),
   ("comfy", "(─‿‿─)♡"),
   ("lovehappy", "(*≧ω≦*)"),
   ("loveee", "(⁄ ⁄>⁄ ▽ ⁄<⁄ ⁄)"),
   ("give", "(ノ= ⩊ = )ノ"),
   ("lovegive", "ღゝ◡╹)ノ♡"),
   ("music", "(￣▽￣)/♫•¨•.¸¸♪"),
   ("stars", ".𖥔 ݁ ˖๋ ࣭ ⭑"),
   ("lovegiving", "⸜(｡˃ ᵕ ˂ )⸝♡")
];

const KAOMOJI_GIF_CATEGORIES: &[(&str, &str)] = &[
   ("dissatisfaction", "pout"),
   ("smug", "smug"),
   ("happy", "happy"),
   ("crying", "cry"),
   ("angry", "angry"),
   ("anger", "angry"),
   ("joy", "happy"),
   ("blush", "blush"),
   ("confused", "confused"),
   ("sleeping", "sleep"),
   ("laughing", "laugh"),
   ("giving", "clap"),
   ("peace", "happy"),
   ("uwu", "blush"),
   ("comfy", "sleep"),
   ("lovehappy", "blowkiss"),
   ("loveee", "blush"),
   ("give", "clap"),
   ("lovegive", "blowkiss"),
   ("music", "dance"),
   ("stars", "happy"),
   ("lovegiving", "blowkiss")
];

const JOKES: &[&str] = &[
   "I don't trust stairs. They're always up to something.",
   "I once had a job at a mirror factory. I could really see myself there.",
   "Why did the coffee file a police report? It got mugged.",
   "I asked the librarian if the library had books on paranoia. She whispered, 'They're right behind you.'",
   "A termite walks into a bar and asks, 'Is the bartender here?'",
   "I tried to catch fog yesterday. I mist.",
   "I have a joke about construction, but I'm still working on it.",
   "Why are fish so smart? They live in schools.",
   "I used to play piano by ear, but now I use my hands.",
   "The electrician's jokes are shocking.",
   "I got a job at a bakery because I kneaded dough.",
   "Why did the tomato blush? It saw the salad dressing.",
   "I opened a restaurant on the moon. Great food, no atmosphere.",
   "I asked the ocean for advice. It gave me a wave.",
   "The calendar went on vacation because it needed a few days off.",
   "I tried to write with a broken pencil. It was pointless.",
   "Why did the stadium get hot? All the fans left.",
   "I wanted to learn about glue, but I got stuck on the basics.",
   "A boiled egg every morning is hard to beat.",
   "Why did the picture go to jail? It was framed.",
   "I don't tell secrets in a cornfield. Too many ears are listening.",
   "The clock factory workers were on strike. They wanted more time off.",
   "I asked my suitcase if it was ready. It said it had a lot of baggage.",
   "The furniture store keeps calling me. I think it's trying to table the discussion.",
   "Why did the banana go to the doctor? It wasn't peeling well.",
   "My vacuum cleaner has terrible jokes. They all suck.",
   "I tried to make a belt out of herbs. It was a waist of thyme.",
   "Why did the cookie visit the doctor? It felt crumby.",
   "The bicycle shop closed because it was going through a rough cycle.",
   "I told my plants a joke. They were rooting for me.",
   "Why do cows wear bells? Because their horns don't work.",
   "I made a playlist for hiking. It has a lot of trail mix.",
   "The bakery burned down. The business is toast.",
   "I used to be a banker, but I lost interest.",
   "Why did the computer go to the doctor? It had a virus.",
   "I asked the grape how it was doing. It said it was wine-ing.",
   "The musician got locked out. He couldn't find the right key.",
   "Why was the broom late? It swept in.",
   "I bought a boat because it was for sail.",
   "The bicycle couldn't stand up by itself. It was exhausted.",
   "I tried to make a joke about sodium, but Na.",
   "Why did the chicken join a band? It had the drumsticks.",
   "My keyboard and I are not speaking. It keeps giving me the silent treatment.",
   "I wanted to tell a time-travel joke, but you didn't like it.",
   "The gardener quit because the work was too mulch.",
   "Why did the orange stop rolling? It ran out of juice.",
   "My phone wanted to join the orchestra, but it couldn't find its signal.",
   "The chef won an award because he brought a lot to the table.",
   "Why don't eggs tell jokes? They might crack each other up.",
   "I bought shoes from a drug dealer. I don't know what he laced them with.",
   "The mountain range had a great career. It had a peak performance.",
   "Why did the computer get cold? Someone left Windows open.",
   "I tried to read a book about anti-gravity. I couldn't put it down.",
   "The broom got promoted because it swept the competition.",
   "I asked the baker for a joke. He said, 'Dough you want to hear one?'",
   "Why was the belt arrested? It held up a pair of trousers.",
   "The bicycle was feeling sad, so I gave it a pep pedal.",
   "I don't trust atoms. They make up everything.",
   "Why did the melon jump into the lake? It wanted to be a watermelon.",
   "My friend said he didn't understand cloning. I told him that makes two of us.",
   "The shoe factory had a sole purpose.",
   "Why did the golfer bring two pairs of trousers? In case he got a hole in one.",
   "I tried to make a joke about a broken elevator. It was an uplifting experience after all.",
   "The baker couldn't stop telling jokes. He had a rye sense of humour.",
   "I asked the lamp for a bright idea. It told me to lighten up.",
   "Why did the computer cross the road? To get to the other site.",
   "My friend opened a gym for lazy people. It's called 'The Bare Minimum'.",
   "I started a band called 1023MB. We haven't got a gig yet.",
   "Why are ghosts bad liars? You can see right through them.",
   "I named my hard drive 'Dawn'. It keeps rising every morning.",
   "The dentist's favourite time is tooth-hurty.",
   "I wanted to buy camouflage trousers, but I couldn't find any.",
   "Why did the robot go on holiday? It needed to recharge its batteries.",
   "My new shoes are made from recycled clocks. They're time-sensitive.",
   "I told my computer I needed a break. It said, 'No problem, I'll go to sleep.'",
   "Why do programmers prefer dark mode? Because light attracts bugs.",
   "I would tell you a UDP joke, but you might not get it.",
   "There are 10 kinds of people: those who understand binary and those who don't.",
   "I tried to organize a hide-and-seek tournament. Good players are hard to find.",
   "My calendar's days are numbered.",
   "I used to hate facial hair, but then it grew on me.",
   "Why did the scarecrow win an award? He was outstanding in his field.",
   "A book fell on my head. I only have my shelf to blame.",
   "I asked the elevator for a joke. It said the story was uplifting.",
   "Why did the bicycle fall over? It was two-tired.",
   "I bought a belt made of watches. It was a waist of time.",
   "I wanted to be a baker, but I couldn't raise the dough.",
   "The shovel was a groundbreaking invention.",
   "I made a pencil with two erasers. It was pointless.",
   "I told a chemistry joke, but there was no reaction.",
   "Why don't skeletons fight? They don't have the guts.",
   "I got fired from the orange juice factory. I couldn't concentrate.",
   "The rotation of Earth really makes my day.",
   "I wondered why the frisbee kept getting bigger. Then it hit me.",
   "I used to be addicted to soap, but I'm clean now.",
   "Why was the math book sad? It had too many problems.",
   "I couldn't figure out why the baseball kept getting bigger. Then it hit me.",
   "I ate a clock yesterday. It was very time-consuming.",
   "The man who invented the door knocker won the no-bell prize.",
   "Why did the computer go to therapy? It had too many unresolved issues."
];

const COMPLIMENTS: &[&str] = &[
   "You make people feel welcome without needing to be the centre of attention.",
   "Your curiosity makes ordinary conversations more interesting.",
   "You have a talent for making complicated things feel manageable.",
   "You bring a calm presence when everyone else is rushing.",
   "Your sense of humour makes difficult days lighter.",
   "You notice details that other people miss.",
   "You make a thoughtful impression and an even better lasting one.",
   "Your creativity is one of your strongest features.",
   "You have a refreshing way of looking at problems.",
   "You make people feel heard.",
   "Your patience deserves more credit.",
   "You have a good instinct for when someone needs encouragement.",
   "You make teamwork feel more natural.",
   "Your determination is genuinely impressive.",
   "You know how to turn a setback into a new plan.",
   "You have excellent timing, especially with a joke.",
   "Your ideas bring something original to the table.",
   "You are more capable than you sometimes give yourself credit for.",
   "You make learning look exciting rather than intimidating.",
   "Your honesty is a strength.",
   "You make quiet moments comfortable.",
   "You have a way of explaining things that makes them click.",
   "You give people room to be themselves.",
   "Your confidence can make others feel more confident too.",
   "You have the courage to ask better questions.",
   "You keep showing up, and that matters.",
   "Your kindness feels genuine, not performative.",
   "You have a knack for finding a useful angle in a messy situation.",
   "You bring a distinct personality to everything you do.",
   "You make small wins feel worth celebrating.",
   "You are good at spotting potential in people.",
   "Your enthusiasm is contagious in the best way.",
   "You have a strong sense of what matters to you.",
   "You can disagree without making people feel small.",
   "Your creativity refuses to stay inside the lines.",
   "You make people laugh without making anyone the punchline.",
   "You have a gift for making new people feel included.",
   "Your resilience is easy to admire.",
   "You think independently and still listen carefully.",
   "You turn ordinary moments into good memories.",
   "Your attention to detail makes a real difference.",
   "You have a quietly impressive work ethic.",
   "You are willing to learn, and that is a powerful quality.",
   "You make generosity look effortless.",
   "You bring a good balance of confidence and humility.",
   "You are the sort of person people remember for the right reasons.",
   "Your perspective can change the direction of a conversation.",
   "You have a talent for making people feel appreciated.",
   "You handle unexpected changes with more grace than you realise.",
   "You are thoughtful in ways that do not need an audience.",
   "You have a great instinct for solving practical problems.",
   "Your optimism is grounded, not naive.",
   "You make a strong effort even when nobody is keeping score.",
   "You know how to make a plan and adapt when it changes.",
   "You have a lovely habit of remembering the little things.",
   "Your curiosity keeps you growing.",
   "You make your friends feel lucky to know you.",
   "You have a good eye for possibilities.",
   "You can bring structure to a chaotic situation.",
   "You are brave enough to start before everything is perfect.",
   "Your laugh has a way of improving the room.",
   "You have a genuine appreciation for other people's strengths.",
   "You make thoughtful choices, even when they take effort.",
   "You are dependable without needing applause for it.",
   "You have a wonderful ability to make an idea your own.",
   "You are comfortable being original.",
   "Your enthusiasm makes people want to join in.",
   "You are good at seeing the human side of a problem.",
   "You make a difference in ways you may never notice.",
   "You bring patience and personality in equal measure.",
   "You are willing to admit when you do not know something.",
   "Your standards push you to make things better.",
   "You make difficult conversations easier to begin.",
   "You have a talent for finding the right words.",
   "You are a reassuring presence when plans go sideways.",
   "You make creativity look like a practical skill.",
   "You have the confidence to be kind.",
   "Your ideas deserve to be heard.",
   "You are good at helping people see another perspective.",
   "You can make a simple day feel memorable.",
   "You have a strong sense of humour and excellent taste in timing.",
   "Your effort shows, even when the result takes time.",
   "You make people feel comfortable asking questions.",
   "You are thoughtful without making a performance of it.",
   "You have an admirable ability to keep things in perspective.",
   "You are the kind of person who makes a group better.",
   "You bring a fresh perspective to familiar problems.",
   "You have a talent for turning curiosity into action.",
   "Your loyalty is something people can count on.",
   "You make room for other people to shine.",
   "You are good at finding humour without losing compassion.",
   "You have a strong sense of personal style.",
   "You make learning from mistakes look like real progress.",
   "You are more than capable of handling what comes next.",
   "Your presence makes conversations feel less forced.",
   "You have a great mix of practicality and imagination.",
   "You remind people that being genuine is a strength.",
   "You make effort look meaningful.",
   "You deserve the same patience you give other people.",
   "You have a lot to be proud of, including the progress nobody else sees."
];

const ROASTS: &[&str] = &[
   "Your Wi-Fi signal has more personality than your last comeback.",
   "Your comebacks arrive by regular mail, and the post office is on strike.",
   "You have the reaction time of a loading screen.",
   "Your brain has more tabs open than RAM available.",
   "You bring everyone so much joy when you leave the voice channel.",
   "Your plans have more plot holes than a rushed movie sequel.",
   "You could trip over a wireless connection.",
   "Your attention span just left to get snacks and never came back.",
   "Your ideas are still buffering.",
   "Your confidence is impressive for someone who clicks 'Remind me tomorrow' on updates.",
   "You have the strategic instincts of a confused shopping trolley.",
   "Your elevator music is playing, but the elevator is stuck.",
   "You could lose an argument with a terms-and-conditions page.",
   "Your inner monologue needs a software update.",
   "You make loading dots look productive.",
   "Your luck has a strict no-refunds policy.",
   "You have the timing of a printer running out of ink.",
   "Your best feature is that you keep giving us new material.",
   "Your keyboard's backspace key is doing more work than you are.",
   "You have the navigation skills of a moth in a disco.",
   "Your brain runs on trial software, and the trial expired years ago.",
   "You have the energy of a phone at one percent battery with no charger in sight.",
   "Your plans need a disclaimer and a responsible adult.",
   "You are the human equivalent of a software update that fixes nothing.",
   "Your logic took a wrong turn and refuses to use the map.",
   "You have a gift for making easy tasks look like optional boss fights.",
   "Your train of thought has been cancelled due to low passenger numbers.",
   "You bring a participation trophy to a conversation and still ask for a recount.",
   "Your excuses have better character development than your decisions.",
   "You are proof that confidence and competence are not automatically bundled together.",
   "Your brain is running on airplane mode.",
   "You make a loading screen feel like a productive colleague.",
   "Your common sense is currently out of office.",
   "Your opinion arrived late and still missed the point.",
   "You have the problem-solving skills of a screen door on a submarine.",
   "You are not the sharpest tool in the shed; you're the instruction leaflet nobody reads.",
   "Your ideas sound like they were assembled from leftover puzzle pieces.",
   "You could make a straight line take a detour.",
   "Your decision-making process is just a coin toss with stage fright.",
   "You have the confidence of a final boss and the preparation of an unskippable tutorial.",
   "Your personality has the texture of unbuttered toast left in the rain.",
   "You are the reason warning labels have to use pictures.",
   "Your comeback needs a comeback of its own.",
   "You have all the urgency of a screensaver.",
   "Your brain's customer support line is permanently busy.",
   "You are a plot twist nobody asked the writers to include.",
   "Your best argument is usually a long pause followed by a louder mistake.",
   "You have the charisma of a damp receipt.",
   "Your presence in a group project is a very persuasive argument for solo work.",
   "You could get lost in a revolving door and blame the architecture.",
   "Your thought process is a maze designed by someone who hates visitors.",
   "You have the strategic depth of a puddle on a warm day.",
   "Your brain is a browser with 47 pop-ups and none of them are useful.",
   "You are what happens when a rough draft refuses to become an edit.",
   "Your level of preparation suggests you thought the event was next month.",
   "You could make a simple yes-or-no question need a committee meeting.",
   "Your standards are on the floor, and somehow you still brought a shovel.",
   "You have the subtlety of a car alarm in a library.",
   "Your logic is held together by a single unverified screenshot.",
   "You are the human version of clicking 'reply all' by accident.",
   "Your confidence has a better publicist than your actual results.",
   "You have the focus of a goldfish watching fireworks through a fogged window.",
   "Your contribution was so quiet even the echo ignored it.",
   "You make bad ideas look like a group project with no group.",
   "Your critical thinking is still waiting for the tutorial to finish.",
   "You have the timing of a calendar notification after the event.",
   "Your common sense has left the server and did not leave a forwarding address.",
   "You are the human equivalent of a typo in a password: nearly right, completely useless.",
   "Your best work is still in the planning stage, and the plan is missing.",
   "You could bring a map to a straight hallway and still ask for directions.",
   "Your attention to detail is impressive when the detail is absolutely irrelevant.",
   "You have the confidence of someone who has never checked their own work.",
   "Your brain is doing a system restore and somehow losing files.",
   "You are a walking 'Are you sure?' dialogue box.",
   "Your ideas are so undercooked the chef sent them back to the farm.",
   "You have a rare talent for being confidently incorrect in several directions at once.",
   "Your best comeback was probably written by someone else, and they want it back.",
   "You make a minor inconvenience look like a three-season drama.",
   "Your plans are held together with hope, tape, and a suspicious lack of evidence.",
   "You are not an acquired taste; you're a software bug people learned to work around.",
   "Your logic has more gaps than a badly paved road.",
   "You could lose a staring contest with a loading icon.",
   "Your brain is the only place where a simple thought needs a project manager.",
   "You have the follow-through of a shopping cart with one broken wheel.",
   "You are a cautionary tale told by people who read the instructions.",
   "Your problem-solving method is to make the problem somebody else's problem.",
   "You have the dramatic timing of a microwave that stops at one second and keeps beeping.",
   "Your presence is like an unskippable ad for a product nobody wants.",
   "You could turn a winning position into a tutorial on what not to do.",
   "Your brain has entered power-saving mode and refuses to wake up.",
   "You are the reason 'undo' is one of the most important inventions in history.",
   "Your self-assessment needs a second opinion and a spreadsheet.",
   "You have the precision of a weather forecast written by a coin.",
   "Your best feature is the mute button people are too polite to use.",
   "You could make a two-step process fail in three different ways.",
   "Your decision-making has the stability of a folding chair on a trampoline.",
   "You are the human equivalent of a meeting that could have been an email.",
   "Your talent for missing the point deserves its own exhibition.",
   "You have the energy of an expired coupon arguing with a cashier.",
   "Your arguments are so thin they need a warning not to fold."
];

const FORTUNES: &[&str] = &[
   "A door you thought was closed may open when you least expect it.",
   "An unexpected conversation will bring you a new perspective.",
   "Your next great idea may arrive at the most inconvenient moment.",
   "Someone remembers a kindness you have long forgotten.",
   "A small risk could lead to a surprisingly rewarding opportunity.",
   "The answer you seek may be hidden in something you already know.",
   "A new chapter begins when you stop rereading the old one.",
   "Good things are quietly making their way toward you.",
   "An ordinary day will become an unforgettable memory.",
   "Your patience will soon reveal why the wait was worthwhile.",
   "A forgotten ambition is ready to find its way back to you.",
   "The smallest step forward can change the entire journey.",
   "A stranger may offer advice worth remembering.",
   "Something you lose will make room for something better.",
   "Your curiosity will lead you somewhere unexpected.",
   "A difficult choice will eventually become a source of strength.",
   "The future is not written, and your next decision matters.",
   "An opportunity disguised as an inconvenience is approaching.",
   "You will find clarity when you stop forcing an answer.",
   "A little courage today may save you years of wondering.",
   "Your most interesting adventure has not happened yet.",
   "A lucky coincidence is waiting somewhere along your path.",
   "What feels like an ending may simply be a transformation.",
   "Trust your instincts, but remember to bring your common sense.",
   "The universe has a peculiar sense of timing. Yours is approaching."
];

const TRUTHS: &[&str] = &[
   "What's a small thing that can instantly improve your mood?",
   "What's a harmless habit you have that other people might find unusual?",
   "What's the most spontaneous decision you've made?",
   "What is something you used to believe as a child?",
   "What's a skill you wish you had learned years ago?",
   "Which song do you secretly know every word to?",
   "What's the funniest misunderstanding you've ever had?",
   "What's one food you could happily eat several days in a row?",
   "What is something you are surprisingly good at?",
   "What's the most unusual compliment you've ever received?",
   "What fictional character do you relate to the most?",
   "What's a movie you can watch over and over?",
   "What's something you've always wanted to try but haven't yet?",
   "What is one thing that always makes you laugh?",
   "What's the strangest dream you can remember?",
   "What's a childhood memory that still makes you smile?",
   "What's one thing you wish people understood about you?",
   "What is your most irrational fear?",
   "What's a tiny inconvenience that annoys you more than it should?",
   "What's the best gift you've ever received?",
   "What's a song that brings back a specific memory?",
   "What's something you pretend to understand but actually don't?",
   "What's the weirdest thing you've ever searched online?",
   "If you could become an expert in one subject overnight, what would it be?",
   "What's the most memorable meal you've ever had?",
   "What's one thing you would never buy, no matter how cheap it was?",
   "Which fictional world would you like to visit for one day?",
   "What is a habit you'd like to build?",
   "What's the most ridiculous argument you've ever had?",
   "What is something you are proud of but rarely mention?",
   "What's the funniest thing you've witnessed in public?",
   "What's a popular trend you never understood?",
   "What's the last thing that made you genuinely excited?",
   "What's one thing you would change about your daily routine?",
   "What is the most useful advice someone has given you?",
   "What's a smell that instantly reminds you of somewhere?",
   "What's something you loved as a child and still enjoy?",
   "What is the most unusual food combination you actually like?",
   "What's one app you use more than you probably should?",
   "What's the worst haircut you've ever had?",
   "What is something you are afraid to fail at?",
   "What's a simple thing that makes you feel appreciated?",
   "What is a fictional villain you find interesting?",
   "What's the longest you've stayed awake, and why?",
   "What's a hobby you'd try if time and money were unlimited?",
   "What's one thing you would put in a time capsule?",
   "What's the funniest nickname you've ever been given?",
   "What is a decision you're glad you made?",
   "What's something you wish you had more time for?",
   "What's one thing you are trying to get better at?",
   "What is the most awkward way you've greeted someone?",
   "What's a place you would love to revisit?",
   "What's the strangest item currently near you?",
   "Which fictional character would make the best roommate?",
   "What's something that instantly makes you lose interest in a conversation?",
   "What's a small luxury you really enjoy?",
   "What is something you changed your mind about recently?",
   "What's the most ridiculous excuse you've ever used?",
   "What's a talent you wish you had?",
   "What is the most interesting fact you know?",
   "What's something you've kept for sentimental reasons?",
   "What's one thing you would do differently if you could relive last week?",
   "What is the funniest message you've accidentally sent to the wrong person?",
   "What's something you find comforting when you're stressed?",
   "What's the most adventurous thing you've eaten?",
   "What is a fear you'd like to overcome?",
   "What's one thing you would like to be remembered for?",
   "What's a harmless secret talent you have?",
   "What is something you collect or used to collect?",
   "What's your favourite way to spend a completely free afternoon?",
   "What's the most useful thing you've learned from a mistake?",
   "What's a word or phrase you say too often?",
   "What's the best surprise you've ever experienced?",
   "What's one thing you would teach everyone if you could?",
   "What is something you find beautiful that others might overlook?",
   "What's the funniest thing a pet has ever done around you?",
   "What's a film, book, or game you think deserves more attention?",
   "What's one rule you would introduce to make life easier?",
   "What's a task you always put off?",
   "What's a game you wish you could experience again for the first time?"
];

const DARES: &[&str] = &[
   "Describe your day using exactly three emojis.",
   "Send a GIF that represents your current mood.",
   "Write your next message as if you were a medieval knight.",
   "Invent a new word and give it a convincing definition.",
   "Give an ordinary object near you an epic backstory.",
   "Describe your favourite snack like it is a luxury product.",
   "Send a sincere compliment to someone in the chat.",
   "Write a one-sentence horror story about a toaster.",
   "Talk like a sports commentator in your next three messages.",
   "Create a slogan for the person who sent you this dare.",
   "Explain how to make a sandwich as if it were rocket science.",
   "Make up a dramatic title for your current situation.",
   "Reply to the next message using only questions.",
   "Describe your favourite film without naming any characters or actors.",
   "Write a haiku about your favourite drink.",
   "Pretend you are a tour guide showing someone around your room.",
   "Send the most wholesome sticker or emoji you can find.",
   "Invent a completely unnecessary household invention.",
   "Write a weather forecast for the mood of this group chat.",
   "Describe a cat as if it were a legendary monster.",
   "Make a three-word motto for the next person who messages.",
   "Use five different emojis to tell a tiny story.",
   "Give a dramatic movie-trailer voice-over for your next message.",
   "Write a fake review of the chair or seat you're using.",
   "Come up with a name for a fictional metal band.",
   "Describe your favourite song without quoting its lyrics.",
   "Write a motivational speech for a very sleepy penguin.",
   "Make up a new holiday and explain how people celebrate it.",
   "Send a message that sounds like a mysterious prophecy.",
   "Try to make the group laugh using one sentence.",
   "Describe your day as the title of a video game.",
   "Give the next person who speaks a ridiculous but friendly title.",
   "Write a short poem about something on your desk.",
   "Invent a new flavour of ice cream and name it.",
   "Explain your favourite hobby like you're pitching it to a dragon.",
   "Send three emojis that describe your ideal weekend.",
   "Write a fake advertisement for a completely ordinary spoon.",
   "Describe the last thing you ate as a restaurant critic.",
   "Make up a conspiracy theory about socks disappearing in the laundry.",
   "Give a pep talk to an imaginary houseplant.",
   "Describe your favourite game using only five words.",
   "Write a text message as if you were a pirate sending a status report.",
   "Create a superhero name based on the last thing you drank.",
   "Send a wholesome message to someone who might need one.",
   "Invent a new sport and explain its most important rule.",
   "Describe a normal household chore as an extreme sport.",
   "Write a dramatic farewell to a snack you just finished.",
   "Make a sentence where every word starts with the same letter.",
   "Give your current mood a scientific-sounding name.",
   "Create a two-line theme song for this group chat.",
   "Describe your favourite season as if it were a person.",
   "Write a fake headline about something that happened today.",
   "Choose an emoji and defend it as the greatest emoji ever made.",
   "Tell the group about a small thing that made you smile recently.",
   "Make up a name for a café owned by aliens.",
   "Explain why a potato would make an excellent detective.",
   "Write a tiny story that includes a lighthouse, a sandwich, and a robot.",
   "Describe your ideal holiday in exactly ten words.",
   "Give an imaginary award to someone in the chat.",
   "Write a polite complaint letter from the perspective of a house cat.",
   "Invent a new emoji and explain what it means.",
   "Send a message that contains no letter 'e'.",
   "Describe your morning routine like a fantasy quest.",
   "Make a pun about the last topic discussed in the chat.",
   "Write a dramatic introduction for the next person who joins the conversation.",
   "Name a fictional planet after your favourite food.",
   "Explain why your favourite colour should be in charge of the world.",
   "Write a short acceptance speech for winning an imaginary award.",
   "Create a recipe for a completely imaginary dessert.",
   "Describe an ordinary Tuesday as if it were a historic event.",
   "Send a message using only lowercase letters for the next five minutes.",
   "Give a friendly nickname to an object near you.",
   "Write a riddle whose answer is something in your room.",
   "Make up a new board game and explain how to win.",
   "Describe the perfect pizza as if you were presenting a scientific discovery.",
   "Write a short dialogue between a moon and a traffic cone.",
   "Create a fictional job title for yourself and explain your duties."
];

const WOULD_YOU_RATHER: &[&str] = &[
   "Would you rather explore the deepest ocean or the far side of the Moon?",
   "Would you rather speak every language or play every musical instrument?",
   "Would you rather have perfect memory or learn any skill twice as fast?",
   "Would you rather live in a fantasy castle or a futuristic space station?",
   "Would you rather travel anywhere for free or eat anywhere for free?",
   "Would you rather understand animals or be able to talk to plants?",
   "Would you rather always have perfect timing or always have perfect luck?",
   "Would you rather revisit one day from your past or preview one day from your future?",
   "Would you rather have a personal chef or a personal driver?",
   "Would you rather never wait in a queue or never sit in traffic?",
   "Would you rather explore a new planet or discover a lost ancient city?",
   "Would you rather have unlimited books or unlimited music?",
   "Would you rather be able to teleport or breathe underwater?",
   "Would you rather live without television or without video games?",
   "Would you rather always know when someone is joking or always know when someone is lying?",
   "Would you rather have a house in the mountains or a house by the sea?",
   "Would you rather have an extra hour every day or an extra day every month?",
   "Would you rather visit the past for one hour or the future for one hour?",
   "Would you rather be able to pause time or rewind it by ten seconds?",
   "Would you rather be able to fly slowly or run extremely fast?",
   "Would you rather have the ability to draw anything perfectly or write any story brilliantly?",
   "Would you rather be able to fly slowly or run extremely fast?",
   "Would you rather live in a world with no ads or no spam messages?",
   "Would you rather have unlimited energy or unlimited patience?",
   "Would you rather master one video game completely or be pretty good at every game?",
   "Would you rather always find a parking spot or always get the best seat?",
   "Would you rather have a robot that cleans or a robot that cooks?",
   "Would you rather spend a week in a rainforest or a week in the Arctic?",
   "Would you rather be able to see ten minutes into the future or hear one person's thoughts for one minute?",
   "Would you rather have a library in your home or a cinema in your home?",
   "Would you rather never lose your keys or never forget a name?",
   "Would you rather have a soundtrack playing for your life or a narrator describing it?",
   "Would you rather be able to communicate with your past self or your future self?",
   "Would you rather live in a small cosy town or a huge vibrant city?",
   "Would you rather have unlimited free travel or unlimited free concert tickets?",
   "Would you rather be an expert chef or an expert photographer?",
   "Would you rather explore a haunted mansion with friends or a mysterious cave alone?",
   "Would you rather own a dragon-sized cat or a cat-sized dragon?",
   "Would you rather have a rewind button for conversations or a pause button for stressful moments?",
   "Would you rather be able to breathe in space or survive at the bottom of the ocean?",
   "Would you rather have a garden that grows any fruit or a kitchen that makes any meal?",
   "Would you rather always have the perfect comeback or always know the perfect thing to say?",
   "Would you rather be able to change the weather locally or change the colour of the sky?",
   "Would you rather discover a new species or find a lost historical artefact?",
   "Would you rather live in a world without deadlines or without alarm clocks?",
   "Would you rather have a photographic memory or an incredible imagination?",
   "Would you rather be able to shrink to the size of an ant or grow as tall as a building?",
   "Would you rather spend a month on a remote island or a month in a busy metropolis?",
   "Would you rather have a home that can move anywhere or a home that never needs maintenance?",
   "Would you rather be able to instantly learn any dance or instantly learn any sport?",
   "Would you rather only communicate through voice messages or only through text messages?",
   "Would you rather have a friendly ghost as a roommate or a tiny dragon as a pet?",
   "Would you rather visit every national park or every major museum in the world?",
   "Would you rather be able to make any plant grow or make any machine work?",
   "Would you rather have unlimited free coffee or unlimited free desserts?",
   "Would you rather always wake up refreshed or always fall asleep instantly?",
   "Would you rather have a map that shows hidden places or a compass that points to adventure?",
   "Would you rather be able to relive your favourite memory or create a new perfect memory?",
   "Would you rather live in a world with talking animals or a world with helpful robots?",
   "Would you rather have a personal library that updates itself or a wardrobe that always fits perfectly?",
   "Would you rather be able to play any song by ear or recognise every bird by its call?",
   "Would you rather spend a day with your favourite author or your favourite game designer?",
   "Would you rather explore a giant treehouse city or an underwater glass city?",
   "Would you rather be able to turn invisible for five minutes or become weightless for an hour?",
   "Would you rather have a perfect sense of direction or never forget where you put things?",
   "Would you rather be known for your creativity or your reliability?",
   "Would you rather have a magical notebook that answers questions or a camera that captures memories perfectly?",
   "Would you rather live through one year in the future or one year in the past?",
   "Would you rather spend a night in a museum or a night in an aquarium?",
   "Would you rather have a pet raven that talks or a dog that can understand every word?",
   "Would you rather be able to control gravity or control light?",
   "Would you rather never have to charge devices or never have to update software?",
   "Would you rather know the history of every object you touch or the future of every place you visit?",
   "Would you rather have a tiny house in the woods or a penthouse overlooking the city?",
   "Would you rather go on a long train journey or a long road trip?",
   "Would you rather have a meal with a historical scientist or a historical artist?",
   "Would you rather own a machine that translates animal sounds or one that translates ancient languages?",
   "Would you rather be able to create perfect 3D models in your mind or compose music in your head?",
   "Would you rather have one completely free day every week or one completely free month every year?",
   "Would you rather always find the best hidden food spots or the best hidden travel destinations?"
];

const MOODS: &[&str] = &[
   "Chaotic good ⚡",
   "Suspiciously productive 🧠",
   "Cozy mode ☕",
   "Final-boss energy 👑",
   "Running on 2% battery 🔋",
   "Main-character soundtrack 🎧",
   "Goblin mode 🧌",
   "Peaceful cloud ☁️",
   "Mildly dramatic 🎭",
   "Ready for side quests 🗺️",
   "Professional daydreamer 💭",
   "Unreasonably optimistic 🌞",
   "Ancient wizard energy 🧙",
   "Quietly plotting greatness ♟️",
   "Powered by snacks 🍪",
   "Late-night philosopher 🌙",
   "Tiny chaos engine 🌀",
   "Currently buffering ⏳",
   "Golden-hour soul 🌅",
   "Unbothered legend 😎",
   "Sleepy but unstoppable 🐻",
   "Creative storm 🎨",
   "Social battery recharging 🔌",
   "Adventure-seeking mode 🧭",
   "Somewhere between genius and nonsense 🧪"
];

const AFFIRMATIONS: &[&str] = &[
   "You do not need to have everything figured out to take the next step.",
   "Progress still counts when it happens quietly.",
   "You are allowed to learn at your own pace.",
   "One difficult moment does not define your whole day.",
   "Your effort matters, even before the results appear.",
   "You can start again without calling the first attempt a failure.",
   "You deserve the same patience you offer to others.",
   "Small improvements can create meaningful change.",
   "You are allowed to take a break and come back stronger.",
   "You have handled difficult days before.",
   "Your ideas deserve room to grow.",
   "You do not have to compare your progress with anyone else's.",
   "Being a beginner is part of becoming good at something.",
   "You can be proud of yourself while still having goals.",
   "Your boundaries are allowed to matter.",
   "A slow day is not a wasted day.",
   "You bring something valuable to the people around you.",
   "You are allowed to change your mind as you learn.",
   "You can do difficult things one manageable step at a time.",
   "Rest is part of progress, not the opposite of it.",
   "You do not need everyone's approval to make a thoughtful choice.",
   "Your curiosity can take you somewhere wonderful.",
   "You are more than your most recent mistake.",
   "It is okay to ask for help when you need it.",
   "You can make today meaningful in a small way.",
   "Your perspective is worth sharing.",
   "You are allowed to celebrate progress before reaching the finish line.",
   "A fresh start can begin with one simple decision.",
   "You have the ability to learn from what happens next.",
   "You deserve kindness, including from yourself."
];

const TOPICS: &[&str] = &[
   "What fictional character would make the best roommate?",
   "What's a game you wish you could experience again for the first time?",
   "Which invention has made everyday life noticeably better?",
   "What's an underrated song, film, or game you recommend?",
   "What would your ideal weekend look like?",
   "Which fictional villain has the most interesting backstory?",
   "What's a food you could happily eat every week?",
   "What small purchase improved your life more than expected?",
   "Which historical period would you visit as a tourist?",
   "What's a skill everyone should try learning once?",
   "If you could design a new theme park, what would its main attraction be?",
   "What piece of technology do you think will change daily life next?",
   "Which fictional location would be the best place to retire?",
   "What's an unpopular opinion you can defend with good arguments?",
   "What makes a story unforgettable?",
   "Which everyday object deserves a redesign?",
   "What would you put inside a time capsule for people 500 years from now?",
   "What is the most interesting mystery you would like solved?",
   "If you could open a small business, what would it sell?",
   "What's a hobby that looks difficult but you'd like to try?",
   "Which animal would be the funniest if it could talk?",
   "What makes a game genuinely fun to replay?",
   "If you could create a new national holiday, what would it celebrate?",
   "What is one place in the world you think everyone should see?",
   "Which fictional friendship would you like to be part of?",
   "What would your dream workspace look and feel like?",
   "What's a simple invention that should already exist?",
   "Which book, movie, or game has the best world-building?",
   "If you could organise a group trip anywhere, where would you go?",
   "What topic could you talk about for hours without getting bored?"
];

const LOW_TIER_GOD_GIFS: &[&str] = &[
    "https://tenor.com/Q12z2idbAP.gif","https://tenor.com/ruMAgQHPuA7.gif","https://tenor.com/mmpAPfXxC7U.gif","https://tenor.com/vF9xISIP3Ms.gif","https://tenor.com/bAZYBNR2vKK.gif",
    "https://tenor.com/eXhl5VpIUyF.gif","https://media.tenor.com/jOB7gTzpdc4AAAAM/lowtiergod.gif","https://media.tenor.com/xFf1gqbXs7UAAAAM/ltg.gif","https://media.tenor.com/AI6MN-C8muAAAAAM/ltg.gif",
    "https://media.tenor.com/pYh_Xp0IuloAAAAM/low-tier-god-ltg.gif","https://tenor.com/bOhks.gif","https://tenor.com/fRXB0zj4Zn9.gif","https://media.tenor.com/FK9Qsf1ctSwAAAAM/ltg.gif",
    "https://media.tenor.com/FkPhfLgpecAAAAAM/low-tier-god-meme.gif","https://tenor.com/sC8PRhaovZ5.gif","https://tenor.com/mnKbigjcXpX.gif","https://tenor.com/bEsfZB8PbJC.gif",
    "https://tenor.com/h0SIgZMtJAp.gif","https://tenor.com/kflkGb7pjuZ.gif","https://tenor.com/fJ4iW9IlKi8.gif","https://tenor.com/jsD4ufcmJQK.gif","https://tenor.com/j4FCB0ZHgg5.gif",
    "https://tenor.com/tFm7q72Bdn1.gif","https://tenor.com/bUYHX.gif","https://tenor.com/et3NfJaN1FA.gif","https://tenor.com/t4W2JeyeOhw.gif","https://tenor.com/bZvMB.gif",
    "https://tenor.com/cz3dsYKGqff.gif","https://tenor.com/gfFNky3hWiy.gif","https://tenor.com/tkJCSUvtZk6.gif","https://tenor.com/bMe6L.gif","https://tenor.com/pslD9Pv97BN.gif",
    "https://tenor.com/2ZzvpaUuRp.gif","https://tenor.com/nS3Yl8fBT6u.gif","https://tenor.com/qwRBe9m093I.gif","https://tenor.com/fFjI0plZNqe.gif","https://tenor.com/4NPYoyjVx6.gif",
    "https://tenor.com/iPCkNsIPxN2.gif","https://tenor.com/gWGm2sFYrX7.gif","https://tenor.com/fupoAbr61Ux.gif","https://tenor.com/b0vTE.gif","https://tenor.com/dYcPFgKr9Eg.gif",
    "https://tenor.com/rQMpaJVn1d7.gif""https://tenor.com/nCDVJOuKvnj.gif","https://tenor.com/hxUB6NVT7Xm.gif","https://tenor.com/l73eEXHhE2M.gif","https://tenor.com/g1TnCt8gQBI.gif",
    "https://tenor.com/s9UeZpe0s42.gif","https://tenor.com/fZXP4liLasU.gif","https://tenor.com/vIC5XTtQK28.gif","https://tenor.com/dOT3KKWTJOl.gif","https://tenor.com/jEZZU1KelHm.gif",
    "https://tenor.com/tdaZcWMC5bA.gif","https://tenor.com/pDCkPOYGw5v.gif","https://tenor.com/kIcFyr1KXtn.gif","https://tenor.com/jITssCGlneR.gif","https://tenor.com/fJ4iW9IlKi8.gif",
    "https://tenor.com/k2zEEdbXyh3.gif","https://tenor.com/bN1iw.gif","https://tenor.com/nNhqQef5GtX.gif","https://tenor.com/oSjmhUyFuU3.gif","https://tenor.com/tcCoBWrKsio.gif",
    "https://tenor.com/vDmhf4Vnul7.gif","https://tenor.com/bq7NhWZhaj.gif","https://tenor.com/bP1dU.gif","https://tenor.com/oAEsgJ9AuL3.gif","https://tenor.com/d9E68JExrTy.gif",
    "https://tenor.com/cLbsaYjFhCp.gif","https://tenor.com/qRsvYxjg1MI.gif","https://tenor.com/b0RfE.gif","https://tenor.com/ioc9aKZ06GO.gif","https://tenor.com/rppQ8yi6o4m.gif",
    "https://tenor.com/fxDL3pT7CYh.gif","https://tenor.com/tj1GtIBxuzO.gif","https://tenor.com/lIvZXKQwbsM.gif","https://tenor.com/pKSzpsvCtPL.gif","https://tenor.com/l67xe71ApGm.gif",
    "https://tenor.com/vUOQKmVxgB1.gif","https://tenor.com/bTfzi.gif","https://tenor.com/q2Ghwzefw68.gif","https://tenor.com/ihXXuU9iXgP.gif","https://tenor.com/bSIF7.gif",
    "https://tenor.com/keiDUw236ha.gif","https://tenor.com/vbFFtudfBHE.gif","https://tenor.com/i6GkoBvnAHE.gif","https://tenor.com/s5hmoNHU1dM.gif","https://tenor.com/vF9xISIP3Ms.gif",
    "https://tenor.com/hGxCQIeKxjX.gif","https://tenor.com/qWkjmb6GMAm.gif","https://tenor.com/r0YT2TcmYcU.gif","https://tenor.com/qVuMolcmxm6.gif","https://tenor.com/kizBCvuW6iA.gif",
    "https://tenor.com/bp1kg1A6oaj.gif","https://tenor.com/l0Nbl0g2eDK.gif","https://tenor.com/j4FCB0ZHgg5.gif","https://tenor.com/vXeNTPHsHii.gif","https://tenor.com/ihXXuU9iXgP.gif",
    "https://tenor.com/bOLbV.gif","https://tenor.com/hNXCil2YM5p.gif","https://tenor.com/bUOjZ.gif","https://tenor.com/vgBnLzUaY8Y.gif","https://tenor.com/pVI3GbXBJLN.gif",
    "https://tenor.com/bn7VK.gif","https://tenor.com/bWaMX.gif","https://tenor.com/qzQZnsheSug.gif","https://tenor.com/mco4Iuz2lUM.gif","https://tenor.com/pvkC2kZl0bl.gif",
    "https://tenor.com/fAjlmAA1mgx.gif","https://tenor.com/cgBMqYr2uLe.gif","https://tenor.com/fFVFi0BfVGb.gif","https://tenor.com/bLlJM.gif","https://tenor.com/hZtTIHkzTmG.gif",
    "https://tenor.com/qLSZWKc646W.gif","https://tenor.com/nowYnkIxAUr.gif","https://tenor.com/q5gVCFA5k07.gif",
];

fn random_u64() -> u64 {
   let clock = SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .unwrap_or_default();
   let time = clock.as_secs().rotate_left(17) ^ u64::from(clock.subsec_nanos());
   RNG_COUNTER.with(|counter| {
      let mut value = counter
         .get()
         .wrapping_add(time)
         .wrapping_add(0x9E37_79B9_7F4A_7C15);
      counter.set(value);
      value ^= value >> 12;
      value ^= value << 25;
      value ^= value >> 27;
      value.wrapping_mul(0x2545_F491_4F6C_DD1D)
   })
}

fn random_index(length: usize) -> usize {
   if length == 0 {
      return 0;
   }
   let modulus = u64::try_from(length).unwrap_or(u64::MAX);
   usize::try_from(random_u64() % modulus).unwrap_or(0)
}

fn pick<T: Copy>(items: &[T]) -> T {
   items[random_index(items.len())]
}

fn random_range(min: u64, max: u64) -> u64 {
   min + (random_u64() % (max - min + 1))
}

fn clean(value: &str) -> &str {
   value.trim()
}

fn text_argument<'a>(arguments: &'a [Argument], name: &str) -> Option<&'a str> {
   arguments
      .iter()
      .find(|argument| argument.name == name)
      .and_then(|argument| match &argument.value {
         CommandValue::Text(value) => Some(value.as_str()),
         _ => None,
      })
}

fn user_argument(arguments: &[Argument], name: &str) -> Option<u64> {
   arguments
      .iter()
      .find(|argument| argument.name == name)
      .and_then(|argument| match &argument.value {
         CommandValue::User(id) => Some(*id),
         _ => None,
      })
}

fn target_prefix(arguments: &[Argument]) -> String {
   user_argument(arguments, "target")
      .map(|id| format!("<@{id}> "))
      .unwrap_or_default()
}

fn media_enabled() -> bool {
   Options::load().external_media_enabled
}

fn is_https_url(url: &str) -> bool {
   url.starts_with("https://")
}

async fn get_json(url: &str) -> Result<Value, String> {
   let response = fetch(HttpRequest {
      method: HttpMethod::Get,
      url: url.to_owned(),
      headers: Vec::new(),
      body: None,
   })
   .await
   .map_err(|_| format!("HTTP request failed for {url}"))?;

   if !(200..300).contains(&response.status) {
      return Err(format!("HTTP {} from {url}", response.status));
   }

   let body = String::from_utf8_lossy(&response.body);
   Value::parse(&body).ok_or_else(|| format!("Invalid JSON returned by {url}"))
}

fn json_text(value: &Value, key: &str) -> Option<String> {
   value.get(key)?.text()
}

fn json_bool(value: &Value, key: &str) -> bool {
   value.get(key).and_then(|field| field.boolean()).unwrap_or(false)
}

fn first_array_url(value: Value, key: &str) -> Option<String> {
   value
      .items()
      .into_iter()
      .next()?
      .get(key)?
      .text()
}

async fn gif_outcome(message: String, category: &str) -> Outcome {
   if !media_enabled() {
      return Outcome::Send(message);
   }

   let endpoint = format!("https://nekos.best/api/v2/{category}");
   let gif = get_json(&endpoint)
      .await
      .ok()
      .and_then(|data| {
         data.get("results")?
            .items()
            .into_iter()
            .next()?
            .get("url")?
            .text()
      })
      .filter(|url| is_https_url(url));

   match gif {
      Some(url) => Outcome::Send(format!("{message}\n{url}")),
      None => Outcome::Send(message),
   }
}

fn media_outcome(
   arguments: &[Argument],
   intro: &str,
   failure: &str,
   url: Result<String, String>,
) -> Outcome {
   match url {
      Ok(url) if is_https_url(&url) => {
         Outcome::Send(format!("{}{intro}\n{url}", target_prefix(arguments)))
      },
      _ => Outcome::Reply(failure.to_owned()),
   }
}

async fn cat_url() -> Result<String, String> {
   let data = get_json("https://api.thecatapi.com/v1/images/search").await?;
   first_array_url(data, "url").filter(|url| is_https_url(url))
      .ok_or_else(|| "the cat service returned no valid image URL".to_owned())
}

async fn bunny_url() -> Result<String, String> {
   let data = get_json("https://animals.maxz.dev/api/rabbit/random").await?;
   json_text(&data, "image")
      .filter(|url| is_https_url(url))
      .ok_or_else(|| "the bunny service returned no valid image URL".to_owned())
}

async fn horse_url() -> Result<String, String> {
   if let Ok(data) = get_json("https://api.openverse.org/v1/images/?q=horse&page_size=20").await {
      if let Some(results) = data.get("results") {
         let mut urls = Vec::new();
         for result in results.items() {
            if json_bool(&result, "mature") {
               continue;
            }
            if let Some(url) = json_text(&result, "url").filter(|url| is_https_url(url)) {
               urls.push(url);
            }
         }
         if !urls.is_empty() {
            return Ok(pick(&urls).clone());
         }
      }
   }

   let fallback = get_json("https://animals.maxz.dev/api/horse/random").await?;
   json_text(&fallback, "image")
      .filter(|url| is_https_url(url))
      .ok_or_else(|| "the horse service returned no valid image URL".to_owned())
}

async fn fox_url() -> Result<String, String> {
   let data = get_json("https://randomfox.ca/floof/").await?;
   json_text(&data, "image")
      .filter(|url| is_https_url(url))
      .ok_or_else(|| "the fox service returned no valid image URL".to_owned())
}

async fn neko_url() -> Result<String, String> {
   let data = get_json("https://nekos.best/api/v2/neko").await?;
   let url = data
      .get("results")
      .and_then(|results| results.items().into_iter().next())
      .and_then(|result| result.get("url"))
      .and_then(|url| url.text());
   url.filter(|url| is_https_url(url))
      .ok_or_else(|| "the neko service returned no valid image URL".to_owned())
}

async fn meme_outcome(arguments: &[Argument]) -> Outcome {
   if !media_enabled() {
      return Outcome::Reply("Remote media commands are disabled in More Slash Commands settings.".to_owned());
   }

   let data = match get_json("https://meme-api.com/gimme/memes").await {
      Ok(data) => data,
      Err(_) => return Outcome::Reply("Couldn't fetch a random meme.".to_owned()),
   };

   if json_bool(&data, "nsfw") || json_bool(&data, "spoiler") {
      return Outcome::Reply("The meme service returned an NSFW or spoiler post. Try /meme again.".to_owned());
   }

   let url = json_text(&data, "url")
      .filter(|url| is_https_url(url))
      .or_else(|| {
         data.get("preview")
            .and_then(|preview| preview.items().into_iter().last())
            .and_then(|preview| preview.text())
            .filter(|url| is_https_url(url))
      });
   let Some(url) = url else {
      return Outcome::Reply("The meme service returned no valid image URL.".to_owned());
   };
   let title = json_text(&data, "title")
      .map(|title| title.chars().take(180).collect::<String>())
      .filter(|title| !title.trim().is_empty())
      .unwrap_or_else(|| "Random meme".to_owned());

   Outcome::Send(format!("{}😂 **{title}**\n{url}", target_prefix(arguments)))
}

fn social_action(tag: Hook, mention: &str) -> Option<(String, &'static str)> {
   let result = match tag {
      Hook::Hug => (format!("🫂 *hugs {mention}*"), "hug"),
      Hook::Slap => (format!("*slaps {mention} around a bit with a large trout*"), "slap"),
      Hook::Bonk => (format!("🔨 *bonks {mention}*"), "bonk"),
      Hook::Highfive => (format!("✋ *high-fives {mention}!"), "highfive"),
      Hook::Pat => (format!("*gives {mention} a gentle pat*"), "pat"),
      Hook::Poke => (format!("👉 *pokes {mention}*"), "poke"),
      Hook::Cuddle => (format!("🤗 *cuddles {mention}*"), "hug"),
      Hook::Wave => (format!("👋 Hey {mention}!"), "wave"),
      Hook::Thank => (format!("💚 Thank you, {mention}!"), "happy"),
      Hook::Kiss => (format!("😘 *sends {mention} a kiss*"), "blowkiss"),
      Hook::Boop => (format!("👉 *boops {mention}*"), "poke"),
      Hook::Bite => (format!("*gives {mention} a playful bite*"), "bite"),
      Hook::Dance => (format!("🕺 {mention}, dance battle. Right now."), "dance"),
      Hook::Cheer => (format!("📣 {mention}, you've got this!"), "happy"),
      Hook::Facepalm => (format!("🤦 {mention}, I have no words."), "facepalm"),
      Hook::Yeet => (format!("🚀 *yeets {mention} into the side quest dimension*"), "yeet"),
      Hook::Compliment => (format!("{mention}, {}", pick(COMPLIMENTS)), "smile"),
      Hook::Roast => (format!("{mention}, {}", pick(ROASTS)), "baka"),
      _ => return None,
   };
   Some(result)
}

fn is_target_social_command(tag: Hook) -> bool {
   matches!(
      tag,
      Hook::Hug
         | Hook::Slap
         | Hook::Bonk
         | Hook::Highfive
         | Hook::Pat
         | Hook::Poke
         | Hook::Cuddle
         | Hook::Wave
         | Hook::Thank
         | Hook::Kiss
         | Hook::Boop
         | Hook::Bite
         | Hook::Dance
         | Hook::Cheer
         | Hook::Facepalm
         | Hook::Yeet
         | Hook::Compliment
         | Hook::Roast
   )
}

fn kaomoji_for(tag: Hook) -> Option<(&'static str, &'static str)> {
   let name = match tag {
      Hook::Dissatisfaction => "dissatisfaction",
      Hook::Smug => "smug",
      Hook::Happy => "happy",
      Hook::Crying => "crying",
      Hook::Angry => "angry",
      Hook::Anger => "anger",
      Hook::Joy => "joy",
      Hook::Blush => "blush",
      Hook::Confused => "confused",
      Hook::Sleeping => "sleeping",
      Hook::Laughing => "laughing",
      Hook::Giving => "giving",
      Hook::Peace => "peace",
      Hook::Uwu => "uwu",
      Hook::Comfy => "comfy",
      Hook::Lovehappy => "lovehappy",
      Hook::Loveee => "loveee",
      Hook::Give => "give",
      Hook::Lovegive => "lovegive",
      Hook::Music => "music",
      Hook::Stars => "stars",
      Hook::Lovegiving => "lovegiving",
      _ => return None,
   };
   let face = KAOMOJI.iter().find(|(key, _)| *key == name)?.1;
   let category = KAOMOJI_GIF_CATEGORIES
      .iter()
      .find(|(key, _)| *key == name)
      .map_or("happy", |(_, category)| *category);
   Some((face, category))
}

#[sunbird_sdk::plugin(
   tags: Hook,
   settings: Options,
   grants: [http],
   description: "Adds playful, funny, social and media slash commands, including random jokes, compliments, roasts, animal images and memes",
   version: "2.7.0",
   author: "Toxin.Zero",
)]
impl Plugin for MoreSlashCommands {
   async fn init() -> Result<(), String> {
      Options::define();
      let mut commands = Vec::new();

      macro_rules! add {
         ($tag:ident, $name:literal, $description:literal $(, $parameter:expr)* $(,)?) => {{
            add_command(
               &mut commands,
               Hook::$tag,
               $name,
               $description,
               vec![$($parameter),*],
            )?;
         }};
      }
      macro_rules! add_simple {
         ($tag:ident, $name:literal, $description:literal) => {{
            add_simple_command(&mut commands, Hook::$tag, $name, $description)?;
         }};
      }

      add_simple!(Coinflip, "coinflip", "Flip a coin");
      add_simple!(Randomnumber, "randomnumber", "Generate a random whole number from 0 to 1000");
      add!(
         Shipname,
         "shipname",
         "Ping two selected users and generate a random compatibility rate",
         parameter("user1", "First person", ParameterKind::User, true),
         parameter("user2", "Second person", ParameterKind::User, true),
      );
      add_simple!(Wyr, "wyr", "Get a random would-you-rather question");
      add_simple!(Truth, "truth", "Get a friendly truth question");
      add_simple!(Dare, "dare", "Get a harmless group-chat dare");
      add_simple!(Mood, "mood", "Generate a random mood for the day");
      add_simple!(Topic, "topic", "Get a random conversation starter");
      add_simple!(Affirmation, "affirmation", "Get a short positive affirmation");

      add!(Hug, "hug", "Send a hug, ping the selected user, and attach a random hug GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Slap, "slap", "Playfully slap the selected user and attach a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Bonk, "bonk", "Bonk the selected user and attach a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Highfive, "highfive", "High-five the selected user and attach a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Pat, "pat", "Pat the selected user and attach a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Poke, "poke", "Poke the selected user and attach a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Cuddle, "cuddle", "Cuddle the selected user and attach a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Wave, "wave", "Wave to the selected user and attach a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Thank, "thank", "Thank the selected user and attach a happy GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Kiss, "kiss", "Send the selected user a friendly kiss GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Boop, "boop", "Boop the selected user's nose with a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Bite, "bite", "Give the selected user a playful bite GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Dance, "dance", "Challenge the selected user to a dance", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Cheer, "cheer", "Cheer on the selected user with a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Facepalm, "facepalm", "Send a facepalm reaction to the selected user", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Yeet, "yeet", "Playfully yeet the selected user with a GIF", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Compliment, "compliment", "Send one of 100 compliments to a selected user", parameter("target", "The person to mention", ParameterKind::User, true));
      add!(Roast, "roast", "Send one of 100 roasts to a selected user, from playful to savage", parameter("target", "The person to mention", ParameterKind::User, true));

      add!(Lenny, "lenny", "Send a lenny face with a smug reaction GIF", parameter("text", "Optional text to include", ParameterKind::Text, false));
      add!(Shrug, "shrug", "Append a shrug emoticon and a shrug GIF", parameter("text", "Optional text to include", ParameterKind::Text, false));
      add!(Tableflip, "tableflip", "Flip a table and attach a table-flip GIF", parameter("text", "Optional text to include", ParameterKind::Text, false));
      add!(Unflip, "unflip", "Put the table back with a reaction GIF", parameter("text", "Optional text to include", ParameterKind::Text, false));
      add_simple!(Kaomoji, "kaomoji", "Send a random kaomoji with a matching GIF");

      for (tag, name) in KAOMOJI_TAGS {
         add_command(
            &mut commands,
            *tag,
            name,
            &format!("Send the {name} kaomoji with a matching reaction GIF"),
            vec![parameter("text", "Optional text to include", ParameterKind::Text, false)],
         )?;
      }

      add_simple!(Joke, "joke", "Tell one of 100 random jokes with a laugh GIF");
      add_simple!(Fortune, "fortune", "Get a random fortune with a happy GIF");

      let optional_target = || parameter("target", "Person to mention (optional)", ParameterKind::User, false);
      add!(Cat, "cat", "Fetch a random cat picture and optionally mention a user", optional_target());
      add!(Bunny, "bunny", "Fetch a random bunny/rabbit picture and optionally mention a user", optional_target());
      add!(Horse, "horse", "Fetch a random horse picture and optionally mention a user", optional_target());
      add!(Fox, "fox", "Fetch a random fox picture and optionally mention a user", optional_target());
      add!(Nekos, "nekos", "Fetch a random neko picture and optionally mention a user", optional_target());
      add!(Lowtiergod, "lowtiergod", "Send a random Low Tier God/LTG Tenor GIF and optionally mention a user", optional_target());
      add!(Meme, "meme", "Send a random safe meme image and optionally mention a user", optional_target());
      add_simple!(Ping, "ping", "Check that More Slash Commands is responding");

      COMMANDS.with_borrow_mut(|held| *held = commands);
      Ok(())
   }

   async fn command(tag: Hook, _args: String, _place: Place) -> Outcome {
      execute_command(tag, Vec::new()).await
   }

   async fn command_with(tag: Hook, arguments: Vec<Argument>, _place: Place) -> Outcome {
      execute_command(tag, arguments).await
   }
}

async fn execute_command(tag: Hook, arguments: Vec<Argument>) -> Outcome {
      if is_target_social_command(tag) {
         let Some(user_id) = user_argument(&arguments, "target") else {
            return Outcome::Reply("Choose a user with the target field.".to_owned());
         };
         let mention = format!("<@{user_id}>");
         if let Some((message, category)) = social_action(tag, &mention) {
            return gif_outcome(message, category).await;
         }
      }

      if let Some((face, category)) = kaomoji_for(tag) {
         let prefix = text_argument(&arguments, "text").map(clean).unwrap_or_default();
         let message = if prefix.is_empty() {
            face.to_owned()
         } else {
            format!("{prefix} {face}")
         };
         return gif_outcome(message, category).await;
      }

      match tag {
         Hook::Coinflip => Outcome::Send(format!(
            "🪙 The coin landed on **{}**",
            if random_range(0, 1) == 0 { "Heads" } else { "Tails" }
         )),
         Hook::Randomnumber => Outcome::Send(format!("🎲 Your random number is **{}**.", random_range(0, 1000))),
         Hook::Shipname => {
            let Some(first) = user_argument(&arguments, "user1") else {
               return Outcome::Reply("Select the first person with the user1 field.".to_owned());
            };
            let Some(second) = user_argument(&arguments, "user2") else {
               return Outcome::Reply("Select the second person with the user2 field.".to_owned());
            };
            if first == second {
               return Outcome::Reply("Choose two different people for /shipname.".to_owned());
            }
            Outcome::Send(format!("💞 <@{first}> and <@{second}> got a compatibility rate of **{}%**.", random_range(0, 100)))
         },
         Hook::Wyr => Outcome::Send(format!("🤔 {}", pick(WOULD_YOU_RATHER))),
         Hook::Truth => Outcome::Send(format!("🗣️ Truth: {}", pick(TRUTHS))),
         Hook::Dare => Outcome::Send(format!("🎯 Dare: {}", pick(DARES))),
         Hook::Mood => Outcome::Send(format!("Your current mood: **{}**", pick(MOODS))),
         Hook::Topic => Outcome::Send(format!("💬 Conversation starter: {}", pick(TOPICS))),
         Hook::Affirmation => Outcome::Send(format!("🌱 {}", pick(AFFIRMATIONS))),
         Hook::Lenny => {
            let prefix = text_argument(&arguments, "text").map(clean).unwrap_or_default();
            gif_outcome(format!("{prefix} ( ͡° ͜ʖ ͡°)" ).trim().to_owned(), "smug").await
         },
         Hook::Shrug => {
            let prefix = text_argument(&arguments, "text").map(clean).unwrap_or_default();
            gif_outcome(format!("{prefix} ¯\\_(ツ)_/¯").trim().to_owned(), "shrug").await
         },
         Hook::Tableflip => {
            let prefix = text_argument(&arguments, "text").map(clean).unwrap_or_default();
            gif_outcome(format!("{prefix} (╯°□°）╯︵ ┻━┻").trim().to_owned(), "tableflip").await
         },
         Hook::Unflip => {
            let prefix = text_argument(&arguments, "text").map(clean).unwrap_or_default();
            gif_outcome(format!("{prefix} ┬─┬ ノ( ゜-゜ノ)").trim().to_owned(), "nod").await
         },
         Hook::Kaomoji => {
            let (face, _) = pick(KAOMOJI);
            gif_outcome(face.to_owned(), "happy").await
         },
         Hook::Joke => gif_outcome(pick(JOKES).to_owned(), "laugh").await,
         Hook::Fortune => gif_outcome(format!("🥠 {}", pick(FORTUNES)), "happy").await,
         Hook::Cat => {
            if !media_enabled() {
               return Outcome::Reply("Remote media commands are disabled in More Commands settings.".to_owned());
            }
            media_outcome(&arguments, "🐱 Here's a random cat for you:", "Couldn't fetch a cat picture", cat_url().await)
         },
         Hook::Bunny => {
            if !media_enabled() {
               return Outcome::Reply("Remote media commands are disabled in More Commands settings.".to_owned());
            }
            media_outcome(&arguments, "🐰 Here's a random bunny for you:", "Couldn't fetch a bunny picture", bunny_url().await)
         },
         Hook::Horse => {
            if !media_enabled() {
               return Outcome::Reply("Remote media commands are disabled in More Commands settings.".to_owned());
            }
            media_outcome(&arguments, "🐴 Here's a random horse for you:", "Couldn't fetch a horse picture", horse_url().await)
         },
         Hook::Fox => {
            if !media_enabled() {
               return Outcome::Reply("Remote media commands are disabled in More Commands settings.".to_owned());
            }
            media_outcome(&arguments, "🦊 Here's a random fox for you:", "Couldn't fetch a fox picture", fox_url().await)
         },
         Hook::Nekos => {
            if !media_enabled() {
               return Outcome::Reply("Remote media commands are disabled in More Commands settings.".to_owned());
            }
            media_outcome(&arguments, "🐱 Here's a neko picture for you:", "Couldn't fetch a neko picture", neko_url().await)
         },
         Hook::Lowtiergod => {
            let mention = target_prefix(&arguments);
            let gif = pick(LOW_TIER_GOD_GIFS);
            Outcome::Send(format!("{mention}your life is everything, look at this gif:\n{gif}"))
         },
         Hook::Meme => meme_outcome(&arguments).await,
         Hook::Ping => Outcome::Reply("Pong! More Slash Commands is working.".to_owned()),
         _ => Outcome::None,
      }
}
