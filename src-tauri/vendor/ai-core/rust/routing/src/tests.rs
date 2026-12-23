use super::*;

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 23).unwrap() // a Wednesday
}
fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, dd).unwrap()
}
fn cat() -> Catalog {
    let p = |id: &str, name: &str, repo: bool| Named { id: id.into(), name: name.into(), aliases: vec![], repo };
    Catalog { projects: vec![p("p1", "Cuentacolores", true), p("p2", "Hireframe", true), p("p3", "Alejandro", false)], people: vec![p("a1", "Coco", false)], has_deliverable: false }
}
fn u(s: &str) -> Vec<Action> {
    understand(s, day(), &cat())
}
fn u1(s: &str) -> Action {
    let mut v = u(s);
    assert_eq!(v.len(), 1, "{s} -> {v:?}");
    v.remove(0)
}
fn after(s: &str) -> Action {
    understand(s, day(), &Catalog { has_deliverable: true, ..cat() }).remove(0)
}

#[test]
fn tasks_with_project_and_date() {
    assert_eq!(u1("Crea una tarea para revisar los sprites en Cuentacolores"), Action::CreateTask { title: "Revisar los sprites".into(), project_id: Some("p1".into()), due: None });
    assert_eq!(u1("apunta como tarea: llamar a Alejandro mañana"), Action::CreateTask { title: "Llamar a Alejandro".into(), project_id: Some("p3".into()), due: Some(d(2026, 12, 24)) });
    assert_eq!(u1("add a task to update the README for Hireframe by friday"), Action::CreateTask { title: "Update the README".into(), project_id: Some("p2".into()), due: Some(d(2026, 12, 25)) });
    assert_eq!(u1("Create a task in Hireframe: check the empty state"), Action::CreateTask { title: "Check the empty state".into(), project_id: Some("p2".into()), due: None });
    assert_eq!(u1("tengo que renovar el dominio"), Action::CreateTask { title: "Renovar el dominio".into(), project_id: None, due: None });
}

#[test]
fn agenda() {
    assert_eq!(u1("Reunión con Alejandro el jueves a las 10"), Action::CreateEvent { title: "Reunión con Alejandro".into(), date: d(2026, 12, 24), time: Some("10:00".into()), event: "call".into() });
    assert_eq!(u1("pon en la agenda la entrega del vídeo el 5 de enero"), Action::CreateEvent { title: "Entrega del vídeo".into(), date: d(2027, 1, 5), time: None, event: "deadline".into() });
    assert_eq!(u1("schedule a call with Craig tomorrow at 4:30 pm"), Action::CreateEvent { title: "Call with Craig".into(), date: d(2026, 12, 24), time: Some("16:30".into()), event: "call".into() });
    assert_eq!(u1("recuérdame pagar el autónomo el 30"), Action::CreateEvent { title: "Pagar el autónomo".into(), date: d(2026, 12, 30), time: None, event: "milestone".into() });
    assert_eq!(u1("Put in the agenda on 2026-12-28: dentist"), Action::CreateEvent { title: "Dentist".into(), date: d(2026, 12, 28), time: None, event: "milestone".into() });
    assert!(matches!(u1("¿qué reunión tengo el jueves?"), Action::Ask { .. }));
}

#[test]
fn projects_clients_ideas_memory() {
    assert_eq!(u1("Crea un proyecto llamado Marea en Game Lab"), Action::CreateProject { name: "Marea".into(), path: None });
    assert_eq!(u1("Create a project for Marta Ruiz called Taller web"), Action::CreateProject { name: "Taller web".into(), path: None });
    assert_eq!(u1("nuevo proyecto Studio OS en ~/studio-os"), Action::CreateProject { name: "Studio OS".into(), path: Some("~/studio-os".into()) });
    assert_eq!(u1("añade un cliente nuevo: Marta Ruiz, Taller Ruiz, marta@ruiz.es"), Action::CreateClient { name: "Marta Ruiz".into(), company: Some("Taller Ruiz".into()), email: Some("marta@ruiz.es".into()) });
    assert_eq!(u1("idea: un juego de pesca nocturna"), Action::CreateIdea { title: "Un juego de pesca nocturna".into() });
    assert_eq!(u1("recuerda que Alejandro prefiere los reels de 15 segundos"), Action::Remember { text: "Alejandro prefiere los reels de 15 segundos".into(), project_id: Some("p3".into()) });
    assert!(matches!(u1("from now on write every caption in Spanish"), Action::Remember { .. }));
}

#[test]
fn done_and_status() {
    assert_eq!(u1("marca revisar los sprites como hecha"), Action::CompleteTask { query: "revisar los sprites".into() });
    assert_eq!(u1("ya he terminado lo del dominio"), Action::CompleteTask { query: "lo del dominio".into() });
    for s in ["¿Qué tengo pendiente?", "qué hay hoy", "what's pending", "¿en qué estáis trabajando?", "¿Qué tengo para hoy?", "how's it going"] {
        assert_eq!(u1(s), Action::Status, "{s}");
    }
}

#[test]
fn work_is_delegated_and_questions_are_not() {
    assert!(matches!(u1("Escribe un post de Instagram para Alejandro"), Action::Delegate { code: false, .. }));
    assert!(matches!(u1("¿Puedes preparar una propuesta para Alejandro?"), Action::Delegate { complexity: Complexity::High, .. }));
    assert!(matches!(u1("quiero que me hagas un guion corto sobre IA local"), Action::Delegate { .. }));
    assert!(matches!(u1("give me 5 names for a fishing game"), Action::Delegate { complexity: Complexity::Low, .. }));
    assert!(matches!(u1("Coco, escribe tres posts sobre el estudio"), Action::Delegate { .. }));
    assert_eq!(person_in("oye Coco, escribe tres posts", &cat()).map(|p| p.id.as_str()), Some("a1"));
    assert!(person_in("Cocodrilos en el juego", &cat()).is_none());
    for s in ["¿Cómo va el rig de Cuentacolores?", "what is a design token", "hola", "gracias", "para el cliente nuevo, ¿qué tono usamos?", "crea"] {
        assert!(matches!(u1(s), Action::Ask { .. }), "{s} -> {:?}", u1(s));
    }
}

#[test]
fn code_needs_a_project_with_a_repository() {
    assert!(matches!(u1("arregla el botón de guardar en Hireframe"), Action::Delegate { code: true, .. }));
    assert!(matches!(u1("arregla el texto de la web de Alejandro"), Action::Delegate { code: false, .. }));
    // Thinking about code is not changing it.
    assert!(matches!(u1("propón un plan para refactorizar Hireframe"), Action::Delegate { code: false, .. }));
}

#[test]
fn a_list_or_a_chain_becomes_several_actions() {
    let v = u("Haz esto:\n- escribe un post para Alejandro\n- crea una tarea para revisar el dominio\n- reunión con Craig mañana a las 9");
    assert_eq!(v.len(), 3);
    assert!(matches!(v[0], Action::Delegate { .. }) && matches!(v[1], Action::CreateTask { .. }) && matches!(v[2], Action::CreateEvent { .. }));
    assert_eq!(u("crea un proyecto llamado Marea y luego escribe un pitch corto del juego").len(), 2);
    let v = u("Haz esto: escribe tres titulares; escribe un guion corto");
    assert!(v.len() == 2 && matches!(&v[0], Action::Delegate { request, .. } if request == "escribe tres titulares"));
    // Pasted notes are not orders.
    assert_eq!(u("Resume esto:\n- las ventas subieron\n- el tráfico bajó").len(), 1);
    assert_eq!(u("escribe un cuento de un pez; el pez vive en un lago").len(), 1);
}

#[test]
fn replies_to_a_finished_piece() {
    assert_eq!(after("me gusta"), Action::Approve);
    assert_eq!(after("looks good, thanks"), Action::Approve);
    assert_eq!(after("descártalo"), Action::Reject);
    assert!(matches!(after("más corto y sin hashtags"), Action::Revise { .. }));
    assert!(matches!(after("me gusta, pero más divertido"), Action::Revise { .. }));
    assert!(matches!(after("make it shorter"), Action::Revise { .. }));
    // Without a piece on the table they are conversation, and a new order is still an order.
    assert!(matches!(u1("me gusta"), Action::Ask { .. }));
    assert!(matches!(after("añade una tarea para publicarlo"), Action::CreateTask { .. }));
}

#[test]
fn stop_and_mode() {
    assert_eq!(u1("para"), Action::Stop);
    assert_eq!(u1("stop it"), Action::Stop);
    assert_eq!(u1("deshazlo"), Action::Undo);
    assert_eq!(u1("cancela todo"), Action::Stop);
    assert_eq!(u1("modo económico"), Action::SetMode { mode: Mode::Economy });
    assert_eq!(u1("switch to quality mode"), Action::SetMode { mode: Mode::Quality });
}

#[test]
fn dates_in_words() {
    let w = |s: &str| parse_when(s, day()).map(|w| (w.date, w.time));
    assert_eq!(w("pasado mañana"), Some((d(2026, 12, 25), None)));
    assert_eq!(w("el miércoles"), Some((d(2026, 12, 30), None)), "today is Wednesday: the next one");
    assert_eq!(w("en dos semanas"), Some((d(2027, 1, 6), None)));
    assert_eq!(w("next week"), Some((d(2026, 12, 28), None)));
    assert_eq!(w("el 15"), Some((d(2027, 1, 15), None)));
    assert_eq!(w("24/12 a las 5 de la tarde"), Some((d(2026, 12, 24), Some("17:00".into()))));
    assert_eq!(w("December 31 at 11pm"), Some((d(2026, 12, 31), Some("23:00".into()))));
    assert_eq!(w("trabajo por la mañana"), None);
    assert_eq!(w("nada"), None);
}

#[test]
fn chat_order_is_private_and_free_first() {
    let l = || vec!["l1".to_string(), "l2".into(), "l3".into()];
    let a = || vec!["claude".to_string()];
    assert_eq!(chat_order(l(), a(), &ChatPolicy { mode: Mode::Turbo, sensitive: false }), ["l1", "l2", "claude"]);
    assert_eq!(chat_order(l(), a(), &ChatPolicy { mode: Mode::Quality, sensitive: false })[0], "claude");
    assert_eq!(chat_order(l(), a(), &ChatPolicy { mode: Mode::Quality, sensitive: true }), l());
    assert_eq!(chat_order(l(), a(), &ChatPolicy { mode: Mode::Economy, sensitive: false }), l());
}

#[test]
fn language_of_the_reply() {
    assert_eq!(language("crea una tarea para el blog"), Lang::Es);
    assert_eq!(language("add a task for the blog"), Lang::En);
    assert_eq!(language("deshazlo"), Lang::Es);
    assert_eq!(language("undo"), Lang::En);
}
