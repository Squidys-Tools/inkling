//! Image and artwork attributions shown on `/credits`.

/// One image credit row.
#[derive(Debug, Clone, Copy)]
pub struct ImageCredit {
    pub title: &'static str,
    pub creator: &'static str,
    pub license: &'static str,
    pub source_file: &'static str,
}

/// Curated public-domain and CC0 imagery attributions used on the marketing site.
pub const IMAGE_CREDITS: &[ImageCredit] = &[
    ImageCredit {
        title: "Earthrise",
        creator: "NASA / Bill Anders",
        license: "Public domain",
        source_file: "NASA-Apollo8-Dec24-Earthrise.jpg",
    },
    ImageCredit {
        title: "Pale Blue Dot",
        creator: "NASA / JPL",
        license: "Public domain",
        source_file: "Pale_Blue_Dot.png",
    },
    ImageCredit {
        title: "Apollo 11 Launch",
        creator: "NASA",
        license: "Public domain",
        source_file: "Apollo_11_Launch_-_GPN-2000-000630.jpg",
    },
    ImageCredit {
        title: "Dawn breaking on wind-carved cliffs",
        creator: "NASA / JPL-Caltech / MSSS",
        license: "Public domain",
        source_file: "NASA’s_Curiosity_Captures_Dawn_Breaking_on_Wind-Carved_Cliffs_(PIA25629).png",
    },
    ImageCredit {
        title: "Aurora Australis from the ISS",
        creator: "NASA / ISS Expedition 23 crew",
        license: "Public domain",
        source_file: "Aurora_Australis_From_ISS.JPG",
    },
    ImageCredit {
        title: "Saturn during Equinox",
        creator: "NASA / JPL / Space Science Institute",
        license: "Public domain",
        source_file: "Saturn_during_Equinox.jpg",
    },
    ImageCredit {
        title: "The Great Wave off Kanagawa",
        creator: "Katsushika Hokusai",
        license: "Public domain",
        source_file: "Tsunami_by_hokusai_19th_century.jpg",
    },
    ImageCredit {
        title: "Sudden Shower over Shin-Ōhashi Bridge and Atake",
        creator: "Utagawa Hiroshige",
        license: "Public domain",
        source_file: "Hiroshige,_Sudden_shower_over_Shin-Ōhashi_bridge_and_Atake,_1857.jpg",
    },
    ImageCredit {
        title: "Cherry Blossoms at Arashiyama",
        creator: "Utagawa Hiroshige / The Metropolitan Museum of Art",
        license: "CC0",
        source_file: "京都名所之内_あらし山満花-Cherry_Blossoms_at_Arashiyama,_from_the_series_Famous_Places_of_Kyōto_MET_DP120462.jpg",
    },
];
