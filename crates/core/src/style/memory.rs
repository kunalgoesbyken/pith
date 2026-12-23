use serde::{Deserialize, Serialize};

use super::recipient::Recipient;
use super::sentence::Sentence;
use crate::files::{check_version, lenient};
use crate::memory::Forgetting;
use crate::{AppCatalog, Config, app_name};

pub const CAPACITY: usize = 200;
pub const PEOPLE_CAPACITY: usize = 10;
pub const PERSON_CAPACITY: usize = 10;
const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub sentence: Sentence,
    pub app: String,
    pub recipient: Option<Recipient>,
    at: u64,
    title: String,
    full_title: String,
}

impl Sample {
    pub fn new(sentence: Sentence, app: &str) -> Self {
        Self {
            sentence,
            app: app_name(app).to_string(),
            recipient: None,
            at: 0,
            title: String::new(),
            full_title: String::new(),
        }
    }

    pub fn seen(self, at: u64, title: &str, full_title: &str) -> Self {
        Self {
            at,
            title: title.to_string(),
            full_title: full_title.to_string(),
            ..self
        }
    }

    pub(super) fn unplaced(self) -> Self {
        self.seen(0, "", "")
    }

    pub fn to(self, recipient: Option<Recipient>) -> Self {
        Self { recipient, ..self }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    recipient: Recipient,
    samples: Vec<Sample>,
}

impl Person {
    pub fn recipient(&self) -> &Recipient {
        &self.recipient
    }

    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StyleMemory {
    entries: Vec<Sample>,
    people: Vec<Person>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    text: String,
    app: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    at: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    full_title: String,
}

#[derive(Serialize, Deserialize)]
struct PersonRecord {
    key: String,
    #[serde(default, deserialize_with = "lenient")]
    entry: Vec<Record>,
}

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default, deserialize_with = "lenient")]
    entry: Vec<Record>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient"
    )]
    person: Vec<PersonRecord>,
}

fn is_zero(at: &u64) -> bool {
    *at == 0
}

fn remember(entries: &mut Vec<Sample>, sample: Sample, capacity: usize, apps: &AppCatalog) {
    entries.retain(|kept| {
        !(kept.sentence == sample.sentence && apps.same_app(&kept.app, &sample.app))
    });
    if entries.len() == capacity {
        entries.remove(0);
    }
    entries.push(sample);
}

fn records(samples: &[Sample]) -> Vec<Record> {
    samples
        .iter()
        .map(|sample| Record {
            text: sample.sentence.as_str().to_string(),
            app: sample.app.clone(),
            at: sample.at,
            title: sample.title.clone(),
            full_title: sample.full_title.clone(),
        })
        .collect()
}

impl StyleMemory {
    pub fn entries(&self) -> &[Sample] {
        &self.entries
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn person(&self, recipient: &Recipient) -> Option<&Person> {
        self.people
            .iter()
            .find(|person| &person.recipient == recipient)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.people.is_empty()
    }

    fn total(&self) -> usize {
        self.entries.len()
            + self
                .people
                .iter()
                .map(|person| person.samples.len())
                .sum::<usize>()
    }

    pub fn learn(&mut self, sample: Sample, apps: &AppCatalog) {
        let mut sample = sample;
        let recipient = sample.recipient.take();
        if let Some(recipient) = recipient {
            self.learn_person(recipient, sample.clone(), apps);
        }
        remember(&mut self.entries, sample, CAPACITY, apps);
    }

    fn learn_person(&mut self, recipient: Recipient, sample: Sample, apps: &AppCatalog) {
        let mut person = match self.people.iter().position(|p| p.recipient == recipient) {
            Some(index) => self.people.remove(index),
            None => Person {
                recipient,
                samples: Vec::new(),
            },
        };
        remember(&mut person.samples, sample, PERSON_CAPACITY, apps);
        if self.people.len() == PEOPLE_CAPACITY {
            self.people.remove(0);
        }
        self.people.push(person);
    }

    fn retain(&mut self, keep: impl Fn(&Sample) -> bool) -> bool {
        let before = self.total();
        self.entries.retain(&keep);
        for person in &mut self.people {
            person.samples.retain(&keep);
        }
        self.people.retain(|person| !person.samples.is_empty());
        self.total() != before
    }

    pub fn forget(&mut self, app: &str, text: &str, apps: &AppCatalog) -> bool {
        self.retain(|kept| !(kept.sentence.as_str() == text && apps.same_app(&kept.app, app)))
    }

    pub fn forget_by(&mut self, scope: &Forgetting, apps: &AppCatalog, now: u64) -> bool {
        self.retain(|kept| {
            let place = (kept.app.as_str(), kept.title.as_str());
            !scope.covers(apps, place, kept.sentence.as_str(), kept.at, now)
        })
    }

    pub fn forget_person(&mut self, recipient: &Recipient, apps: &AppCatalog) -> bool {
        let Some(index) = self.people.iter().position(|p| &p.recipient == recipient) else {
            return false;
        };
        let person = self.people.remove(index);
        self.entries.retain(|kept| {
            !person
                .samples
                .iter()
                .any(|own| own.sentence == kept.sentence && apps.same_app(&own.app, &kept.app))
        });
        true
    }

    pub fn forget_excluded(&mut self, config: &Config) -> bool {
        self.retain(|kept| {
            !config.is_blocked(&kept.app)
                && config.remembers(&kept.app)
                && !config.hides_title(&kept.title)
                && !config.hides_title(&kept.full_title)
        })
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.people.clear();
    }

    pub fn parse(source: &str, apps: &AppCatalog) -> Result<Self, String> {
        let document: Document = toml_edit::de::from_str(source).map_err(|e| e.to_string())?;
        check_version(document.version, VERSION, "style memory")?;
        let mut memory = Self::default();
        for record in document.entry {
            if let Some(sentence) = Sentence::learnable(&record.text) {
                let sample = Sample::new(sentence, &record.app).seen(
                    record.at,
                    &record.title,
                    &record.full_title,
                );
                memory.learn(sample, apps);
            }
        }
        for person in document.person {
            let Some(recipient) = Recipient::from_key(&person.key) else {
                continue;
            };
            for record in person.entry {
                if let Some(sentence) = Sentence::learnable(&record.text) {
                    let sample = Sample::new(sentence, &record.app).seen(
                        record.at,
                        &record.title,
                        &record.full_title,
                    );
                    memory.learn_person(recipient.clone(), sample, apps);
                }
            }
        }
        Ok(memory)
    }

    pub fn render(&self) -> Result<String, String> {
        let document = Document {
            version: VERSION,
            entry: records(&self.entries),
            person: self
                .people
                .iter()
                .map(|person| PersonRecord {
                    key: person.recipient.key().to_string(),
                    entry: records(&person.samples),
                })
                .collect(),
        };
        toml_edit::ser::to_string_pretty(&document).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentence(text: &str) -> Sentence {
        Sentence::learnable(text).unwrap()
    }

    fn to(person: &str, text: &str, app: &str) -> Sample {
        Sample::new(sentence(text), app).to(Recipient::from_key(person))
    }

    fn counts(memory: &StyleMemory) -> (usize, Vec<(String, usize)>) {
        let people = memory
            .people()
            .iter()
            .map(|p| (p.recipient().key().to_string(), p.samples().len()))
            .collect();
        (memory.entries().len(), people)
    }

    #[test]
    fn a_sentence_for_two_people_is_one_global_row() {
        let mut memory = StyleMemory::default();
        let text = "sounds good, see you at seven then.";
        memory.learn(to("priya", text, "slack"), &AppCatalog::EMPTY);
        memory.learn(to("rahul", text, "slack"), &AppCatalog::EMPTY);
        assert_eq!(
            counts(&memory),
            (1, vec![("priya".into(), 1), ("rahul".into(), 1)])
        );
        assert!(memory.entries().iter().all(|s| s.recipient.is_none()));
    }

    #[test]
    fn people_and_their_sentences_are_capped() {
        let mut memory = StyleMemory::default();
        for n in 0..PERSON_CAPACITY + 3 {
            let text = format!("this is the sentence number {}, ok.", "x".repeat(n + 1));
            memory.learn(to("priya", &text, "slack"), &AppCatalog::EMPTY);
        }
        let priya = Recipient::from_key("priya").unwrap();
        let kept: Vec<&str> = memory
            .person(&priya)
            .unwrap()
            .samples()
            .iter()
            .map(|s| s.sentence.as_str())
            .collect();
        assert_eq!(kept.len(), PERSON_CAPACITY);
        assert!(kept[0].contains(&"x".repeat(4)));
        for n in 0..PEOPLE_CAPACITY + 1 {
            let text = "a fresh sentence for somebody else, ok.";
            memory.learn(to(&format!("person{n}"), text, "slack"), &AppCatalog::EMPTY);
        }
        assert_eq!(memory.people().len(), PEOPLE_CAPACITY);
        assert!(memory.person(&priya).is_none());
    }

    #[test]
    fn files_round_trip_and_old_files_load() {
        let mut memory = StyleMemory::default();
        memory.learn(
            to(
                "priya sharma",
                "sounds good, see you at seven then.",
                "slack",
            ),
            &AppCatalog::EMPTY,
        );
        memory.learn(
            Sample::new(sentence("thank you for the update on the plan."), "word"),
            &AppCatalog::EMPTY,
        );
        let text = memory.render().unwrap();
        assert_eq!(
            StyleMemory::parse(&text, &AppCatalog::EMPTY).unwrap(),
            memory
        );
        let old = "version = 1\n\n[[entry]]\ntext = \"thank you for the update on the plan.\"\napp = \"word\"\n";
        let loaded = StyleMemory::parse(old, &AppCatalog::EMPTY).unwrap();
        assert_eq!(counts(&loaded), (1, vec![]));
        let plain = loaded.render().unwrap();
        assert!(!plain.contains("person"));
    }

    #[test]
    fn hand_edited_people_files_keep_the_drop_rules() {
        let source = r##"version = 1

[[person]]
key = "priya"

[[person.entry]]
text = "mail me at someone@example.com about it."
app = "slack"

[[person.entry]]
text = "open https://example.com/start for the details."
app = "slack"

[[person.entry]]
text = "sounds good, see you at seven then."
app = "slack"

[[person]]
key = "a, b"

[[person.entry]]
text = "sounds good, see you at seven then."
app = "slack"
"##;
        let memory = StyleMemory::parse(source, &AppCatalog::EMPTY).unwrap();
        assert_eq!(counts(&memory), (0, vec![("priya".into(), 1)]));
    }

    #[test]
    fn forgetting_a_person_removes_their_sentences_everywhere() {
        let mut memory = StyleMemory::default();
        memory.learn(
            to("priya", "sounds good, see you at seven then.", "slack"),
            &AppCatalog::EMPTY,
        );
        memory.learn(
            Sample::new(sentence("thank you for the update on the plan."), "slack"),
            &AppCatalog::EMPTY,
        );
        let priya = Recipient::from_key("priya").unwrap();
        assert!(memory.forget_person(&priya, &AppCatalog::EMPTY));
        assert!(!memory.forget_person(&priya, &AppCatalog::EMPTY));
        assert_eq!(counts(&memory), (1, vec![]));
    }

    #[test]
    fn forgetting_a_sentence_removes_it_from_the_people_too() {
        let mut memory = StyleMemory::default();
        let text = "sounds good, see you at seven then.";
        memory.learn(to("priya", text, "slack"), &AppCatalog::EMPTY);
        assert!(memory.forget("slack", text, &AppCatalog::EMPTY));
        assert!(memory.is_empty());
    }

    #[test]
    fn blocking_an_app_removes_its_person_samples() {
        let mut memory = StyleMemory::default();
        memory.learn(
            to("priya", "sounds good, see you at seven then.", "slack"),
            &AppCatalog::EMPTY,
        );
        memory.learn(
            to("priya", "thank you for the update on the plan.", "word"),
            &AppCatalog::EMPTY,
        );
        memory.learn(
            to("rahul", "sounds good, see you at seven then.", "slack"),
            &AppCatalog::EMPTY,
        );
        let config = Config {
            blocked_apps: vec!["slack".into()],
            ..Config::default()
        };
        assert!(memory.forget_excluded(&config));
        assert_eq!(counts(&memory), (1, vec![("priya".into(), 1)]));
    }
}
