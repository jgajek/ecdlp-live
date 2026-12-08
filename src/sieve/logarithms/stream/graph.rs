//! Exact equation deduplication plus two CSR incidence directions. Full row
//! payloads and coefficients live on disk, not in the large-prime graph.
use super::*;
use std::collections::VecDeque;
pub(super) struct Graph {
    index: BTreeMap<[u8; 32], u32>,
    columns: BTreeMap<Column, u32>,
    pub records: Vec<spool::Meta>,
    offsets: Vec<u32>,
    incidences: Vec<u32>,
    pub duplicates: u64,
}
impl Graph {
    pub fn new() -> Self {
        Self {
            index: BTreeMap::new(),
            columns: BTreeMap::new(),
            records: Vec::new(),
            offsets: vec![0],
            incidences: Vec::new(),
            duplicates: 0,
        }
    }
    pub fn add(
        &mut self,
        spool: &mut spool::Spool,
        key: equation::Key,
        source: u32,
        row: &relations::Row,
        bound: u32,
        limits: &Limits,
    ) -> Result<()> {
        let hash = Sha256::digest(serde_json::to_vec(&key)?).into();
        self.add_hashed(spool, key, source, row, bound, limits, hash)
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_hashed(
        &mut self,
        spool: &mut spool::Spool,
        key: equation::Key,
        source: u32,
        row: &relations::Row,
        bound: u32,
        limits: &Limits,
        hash: [u8; 32],
    ) -> Result<()> {
        let previous = self.index.get(&hash).copied();
        let mut candidate = previous;
        while let Some(i) = candidate {
            let old = spool.read(&self.records[i as usize])?;
            if old.key == key {
                self.duplicates += 1;
                return Ok(());
            }
            if old.previous.is_some_and(|p| p >= i) {
                return Err("invalid filter collision chain".into());
            }
            candidate = old.previous;
        }
        if self.records.len() >= limits.rows as usize {
            return Err("filter unique equation budget exceeded".into());
        }
        for (column, _) in &key.terms {
            if !matches!(column,Column::Ideal{prime,..} if *prime>u64::from(bound)) {
                continue;
            }
            let index = if let Some(&i) = self.columns.get(column) {
                i
            } else {
                if self.columns.len() >= limits.columns as usize {
                    return Err("filter large-prime column budget exceeded".into());
                }
                let i = self.columns.len() as u32;
                self.columns.insert(column.clone(), i);
                i
            };
            if self.incidences.len() >= limits.terms as usize {
                return Err("filter incidence budget exceeded".into());
            }
            self.incidences.push(index);
        }
        let i = self.records.len() as u32;
        let meta = spool.append(&spool::Record {
            previous,
            key,
            source,
            row: row.clone(),
        })?;
        self.records.push(meta);
        self.offsets.push(self.incidences.len() as u32);
        self.index.insert(hash, i);
        Ok(())
    }
    pub fn columns(&self) -> usize {
        self.columns.len()
    }
    pub fn incidences(&self) -> usize {
        self.incidences.len()
    }
    pub fn peel(&self, control: &Control) -> Result<Vec<bool>> {
        control.check()?;
        let mut degree = vec![0u32; self.columns.len()];
        for (i, &column) in self.incidences.iter().enumerate() {
            if i % 4096 == 0 {
                control.check()?;
            }
            degree[column as usize] += 1;
        }
        let mut starts = Vec::with_capacity(degree.len() + 1);
        starts.push(0usize);
        for &n in &degree {
            starts.push(starts.last().unwrap() + n as usize);
        }
        let mut cursor = starts[..degree.len()].to_vec();
        let mut incident = vec![0u32; self.incidences.len()];
        for row in 0..self.records.len() {
            control.check()?;
            for &c in &self.incidences[self.offsets[row] as usize..self.offsets[row + 1] as usize] {
                incident[cursor[c as usize]] = row as u32;
                cursor[c as usize] += 1;
            }
        }
        drop(cursor);
        let mut queue: VecDeque<_> = degree
            .iter()
            .enumerate()
            .filter(|(_, n)| **n == 1)
            .map(|(i, _)| i)
            .collect();
        let mut live = vec![true; self.records.len()];
        while let Some(c) = queue.pop_front() {
            control.check()?;
            if degree[c] != 1 {
                continue;
            }
            let row = *incident[starts[c]..starts[c + 1]]
                .iter()
                .find(|&&r| live[r as usize])
                .ok_or("missing filter singleton incidence")? as usize;
            live[row] = false;
            for &column in
                &self.incidences[self.offsets[row] as usize..self.offsets[row + 1] as usize]
            {
                let i = column as usize;
                degree[i] -= 1;
                if degree[i] == 1 {
                    queue.push_back(i);
                }
            }
        }
        Ok(live)
    }
}
