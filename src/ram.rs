//! Barrettes de mémoire, d'après l'inventaire que la carte mère donne à Windows (SMBIOS). Lecture seule.
//! Leur éclairage passe par le bus interne de la carte mère : il faut un pilote, donc OpenRGB.
use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};

#[derive(Clone, Debug, PartialEq)]
pub struct Stick {
    pub maker: String,
    pub part: String,
    /// 4 pour DDR4, 5 pour DDR5, 0 pour le reste.
    pub ddr: u8,
}
impl Stick {
    pub fn aorus(&self) -> bool {
        let (m, p) = (self.maker.to_lowercase(), self.part.to_lowercase());
        let gigabyte = m.contains("gigabyte") || m.contains("giga-byte") || m.contains("giga byte");
        p.contains("aorus") || p.starts_with("gp-ar") || (gigabyte && p.starts_with("ar"))
    }
}

pub fn sticks() -> Vec<Stick> {
    unsafe {
        let n = GetSystemFirmwareTable(RSMB, 0, None);
        let mut b = vec![0u8; n as usize];
        let n = GetSystemFirmwareTable(RSMB, 0, Some(&mut b)) as usize;
        b.truncate(n);
        // huit octets d'en-tête ajoutés par Windows
        parse(b.get(8..).unwrap_or_default())
    }
}
fn parse(mut t: &[u8]) -> Vec<Stick> {
    let mut out = vec![];
    while t.len() >= 4 && t[1] >= 4 && t.len() >= t[1] as usize {
        let (head, rest) = t.split_at(t[1] as usize);
        // les textes suivent, séparés par un zéro et terminés par deux
        let Some(end) = rest.windows(2).position(|w| w == [0, 0]) else { break };
        let texts: Vec<_> = rest[..end].split(|b| *b == 0).map(|s| String::from_utf8_lossy(s).trim().to_string()).collect();
        let text = |at: usize| head.get(at).and_then(|n| texts.get((*n as usize).checked_sub(1)?)).cloned().unwrap_or_default();
        let size = head.get(12..14).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        if head[0] == 17 && size != 0 {
            out.push(Stick { maker: text(0x17), part: text(0x1a), ddr: match head.get(0x12) { Some(0x1a) => 4, Some(0x22) => 5, _ => 0 } });
        }
        t = &rest[end + 2..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(size: u16, kind: u8, texts: &[&str]) -> Vec<u8> {
        let mut h = vec![0u8; 0x1b];
        (h[0], h[1], h[0x12], h[0x17], h[0x1a]) = (17, 0x1b, kind, 1, 2);
        h[12..14].copy_from_slice(&size.to_le_bytes());
        for t in texts {
            h.extend(t.as_bytes());
            h.push(0);
        }
        h.push(0);
        h
    }
    #[test]
    fn lecture_des_barrettes() {
        let mut t = vec![2, 4, 0, 0, 0, 0]; // une autre entrée, sans texte
        t.extend(entry(8192, 0x1a, &["GIGABYTE", "GP-AR36C18S8K2HU416R  "]));
        t.extend(entry(0, 0x1a, &["GIGABYTE", "emplacement vide"]));
        t.extend(entry(16384, 0x22, &["Gigabyte", "ARS32G60D5R"]));
        t.extend(entry(8192, 0x1a, &["Micron Technology", "4ATF1G64AZ-3G2F1"]));
        t.extend(entry(8192, 0x1a, &["GIGABYTE", "GP-GR26C16S8K2HU416"]));
        let v = parse(&t);
        assert_eq!(v.iter().map(|s| (s.ddr, s.aorus())).collect::<Vec<_>>(), [(4, true), (5, true), (4, false), (4, false)]);
        assert_eq!(v[0].part, "GP-AR36C18S8K2HU416R");
        for n in 0..t.len() {
            parse(&t[..n]); // une table coupée ne fait jamais planter
        }
    }
    #[test]
    fn lecture_du_vrai_pc() {
        println!("{:?}", sticks());
    }
}
