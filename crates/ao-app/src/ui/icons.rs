//! Line icons drawn for AO on a 24 px grid: 1.7 px strokes, round caps, slightly open shapes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Icon { Listen, Library, Search, Scope, Sound, Gear, Play, Pause, Next, Prev, Shuffle, Repeat, RepeatOne, Heart, HeartOn, Queue, Volume, Mute, Lyrics, Close, Plus, Back, Folder, Expand, Min, Max, Dots, Check, Disc, Trash, Logo, Word, Stats, Moon, Star, StarOn, Mini, Refresh, Sort, Map, Blank, Info, Phone, Link, Key, Person, Save, Up, Down }

pub fn svg(i: Icon) -> (String, bool) {
    use Icon::*;
    let body = match i {
        Logo => return (include_str!("../../../../assets/brand/ao-symbol-color.svg").into(), true),
        Word => return (include_str!("../../../../assets/brand/ao-wordmark-outlined.svg").into(), false),
        Listen => "<path d='M4 14v-2a8 8 0 0 1 16 0v2'/><rect x='3' y='14' width='4' height='6' rx='1.8'/><rect x='17' y='14' width='4' height='6' rx='1.8'/>",
        Library => "<path d='M4.5 4.5v15M9 4.5v15M13.2 5.2l4.6 14'/><path d='M18.6 4.5 20.5 10'/>",
        Search => "<circle cx='10.5' cy='10.5' r='6.2'/><path d='m15.3 15.3 4.6 4.6'/>",
        Scope => "<path d='M2.8 12h2.4l2-6.5 3.4 14 3.2-11 2 5.5 1.2-2h4.2'/>",
        Sound => "<path d='M5 4v7M5 15.5V20M12 4v2.5M12 11v9M19 4v9M19 17.5V20'/><circle cx='5' cy='13.2' r='2.1'/><circle cx='12' cy='8.7' r='2.1'/><circle cx='19' cy='15.2' r='2.1'/>",
        Gear => "<circle cx='12' cy='12' r='3'/><path d='M12 3.2v2.6M12 18.2v2.6M20.8 12h-2.6M5.8 12H3.2M18.2 5.8l-1.8 1.8M7.6 16.4l-1.8 1.8M18.2 18.2l-1.8-1.8M7.6 7.6 5.8 5.8'/>",
        Play => return (solid("<path d='M8 5.3c0-1 1-1.6 1.9-1.1l10 6.1c.9.5.9 1.8 0 2.4l-10 6.1c-.9.5-1.9-.1-1.9-1.1z' transform='translate(-1 .5)'/>"), false),
        Pause => return (solid("<rect x='6.2' y='4.6' width='4.1' height='14.8' rx='1.3'/><rect x='13.7' y='4.6' width='4.1' height='14.8' rx='1.3'/>"), false),
        Next => return (solid("<path d='M5 6.4c0-.9.9-1.4 1.6-.9l8 5.6c.6.4.6 1.3 0 1.8l-8 5.6c-.7.5-1.6 0-1.6-.9z'/><rect x='16.6' y='5.2' width='2.5' height='13.6' rx='1.1'/>"), false),
        Prev => return (solid("<path d='M19 6.4c0-.9-.9-1.4-1.6-.9l-8 5.6c-.6.4-.6 1.3 0 1.8l8 5.6c.7.5 1.6 0 1.6-.9z'/><rect x='4.9' y='5.2' width='2.5' height='13.6' rx='1.1'/>"), false),
        Shuffle => "<path d='M3.5 7h3c5 0 6 10 11 10h3M3.5 17h3c1.7 0 2.9-1.2 3.9-2.8M13.2 9.4C14.2 8 15.500 7 17.500 7h3'/><path d='m18 4.500 2.500 2.500L18 9.500M18 14.500l2.500 2.500-2.500 2.500'/>",
        Repeat => "<path d='M4 11V9.500A3 3 0 0 1 7 6.500h12.500M20 13v1.500a3 3 0 0 1-3 3H4.500'/><path d='m17 4 2.500 2.500L17 9M7 15l-2.500 2.500L7 20'/>",
        RepeatOne => "<path d='M4 11V9.500A3 3 0 0 1 7 6.500h12.500M20 13v1.500a3 3 0 0 1-3 3H4.500'/><path d='m17 4 2.500 2.500L17 9M7 15l-2.500 2.500L7 20M11 10.700l1.300-.7v4.200'/>",
        Heart => "<path d='M12 19.500C5.500 15.300 3.500 12 3.500 8.900A4.400 4.400 0 0 1 12 7.300a4.400 4.400 0 0 1 8.500 1.600c0 3.100-2 6.400-8.500 10.600z'/>",
        HeartOn => return (solid("<path d='M12 20.300C5.300 16 2.700 12.500 2.700 8.900A5.200 5.200 0 0 1 12 5.900a5.200 5.200 0 0 1 9.300 3c0 3.600-2.600 7.100-9.300 11.400z'/>"), false),
        Queue => "<path d='M4 6.500h16M4 11.500h10M4 16.500h7'/><path d='m16 13.500 4.500 2.800-4.500 2.800z'/>",
        Volume => "<path d='M4 9.700v4.600h3l4.500 3.700V6L7 9.700z'/><path d='M15 9.200a4 4 0 0 1 0 5.600M17.700 6.700a7.500 7.500 0 0 1 0 10.600'/>",
        Mute => "<path d='M4 9.700v4.600h3l4.500 3.700V6L7 9.700z'/><path d='m15.500 9.500 5 5M20.500 9.500l-5 5'/>",
        Lyrics => "<path d='M4 6h12M4 11h16M4 16h8'/><path d='M17 15.500v4.800'/><circle cx='15.400' cy='20.200' r='1.600'/>",
        Close => "<path d='m6 6 12 12M18 6 6 18'/>",
        Plus => "<path d='M12 5v14M5 12h14'/>",
        Back => "<path d='M14.500 5.500 8 12l6.500 6.500'/>",
        Folder => "<path d='M3.500 7.200c0-1 .8-1.700 1.700-1.700h4l2 2.300h7.600c1 0 1.700.8 1.700 1.700v7.800c0 1-.8 1.700-1.700 1.700H5.200c-1 0-1.700-.8-1.700-1.700z'/>",
        Expand => "<path d='M14 4.500h5.500V10M10 19.500H4.500V14M19 5l-6 6M5 19l6-6'/>",
        Min => "<path d='M6 12h12'/>",
        Max => "<rect x='6.500' y='6.500' width='11' height='11' rx='1.500'/>",
        Dots => return (solid("<circle cx='5.500' cy='12' r='1.600'/><circle cx='12' cy='12' r='1.600'/><circle cx='18.500' cy='12' r='1.600'/>"), false),
        Check => "<path d='m5 12.500 4.700 4.700L19 7.500'/>",
        Disc => "<circle cx='12' cy='12' r='8.500'/><circle cx='12' cy='12' r='2.400'/><path d='M12 6.200a5.800 5.800 0 0 1 5.800 5.800'/>",
        Stats => "<path d='M5 20v-7M10 20V8M15 20v-9M20 20V4'/>",
        Moon => "<path d='M19.5 14.2A8 8 0 0 1 9.800 4.500a8 8 0 1 0 9.700 9.700z'/>",
        Star => "<path d='m12 4 2.450 5 5.500.8-4 3.850.95 5.450L12 16.500l-4.900 2.600.95-5.450-4-3.850 5.500-.8z'/>",
        StarOn => return (solid("<path d='m12 3.200 2.700 5.500 6.100.9-4.400 4.250 1.050 6.050L12 17.050 6.550 19.900l1.050-6.050L3.200 9.600l6.100-.9z'/>"), false),
        Mini => "<rect x='3.500' y='5' width='17' height='14' rx='2.500'/><rect x='11.500' y='11.500' width='6.500' height='4.500' rx='1.300' fill='#fff'/>",
        Refresh => "<path d='M19.500 12a7.500 7.500 0 1 1-2.200-5.300L19.500 9'/><path d='M19.500 4.500V9H15'/>",
        Sort => "<path d='M7 5v14M4 16l3 3 3-3M13 7h7M13 12h5M13 17h3'/>",
        Map => "<circle cx='6' cy='7' r='2.300'/><circle cx='17.500' cy='6' r='1.700'/><circle cx='13' cy='17' r='2.800'/><path d='M8.300 7 15.800 6.200M7.200 9l4.400 5.700M16.700 7.600l-2.600 6.800'/>",
        Blank => "",
        Up => "<path d='m6 14.500 6-6 6 6'/>",
        Down => "<path d='m6 9.500 6 6 6-6'/>",
        Info => "<circle cx='12' cy='12' r='8.500'/><path d='M12 11v5.200M12 7.800v.1'/>",
        Phone => "<rect x='7' y='3.500' width='10' height='17' rx='2.300'/><path d='M11 17.500h2'/>",
        Link => "<path d='M10 14a4 4 0 0 0 5.700 0l3-3A4 4 0 0 0 13 5.300l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1-1'/>",
        Key => "<rect x='3' y='6.500' width='18' height='11' rx='2.200'/><path d='M7 10.500v.1M10.500 10.500v.1M14 10.500v.1M17.300 10.500v.1M8.500 14h7'/>",
        Person => "<circle cx='12' cy='8.500' r='3.700'/><path d='M4.800 19.500c1-3.600 3.700-5.300 7.200-5.300s6.200 1.700 7.200 5.300'/>",
        Save => "<path d='M12 4v11M7.500 10.800 12 15.300l4.500-4.500M5 19.500h14'/>",
        Trash => "<path d='M5 7h14M9.500 7V4.800h5V7M7 7l.8 12.500h8.400L17 7M10.300 10.500v5.500M13.700 10.500v5.500'/>",
    };
    (format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' width='24' height='24' fill='none' stroke='#fff' stroke-width='1.7' stroke-linecap='round' stroke-linejoin='round'>{body}</svg>"), false)
}
fn solid(b: &str) -> String { format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' width='24' height='24' fill='#fff'>{b}</svg>") }
