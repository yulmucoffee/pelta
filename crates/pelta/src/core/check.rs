use super::shell;
use super::text::one_line;

const KEY: usize = 120;
const CHECKERS: &[&str] = &[
    "make",
    "just",
    "task",
    "cargo",
    "npm",
    "npx",
    "pnpm",
    "yarn",
    "bun",
    "deno",
    "node",
    "tsc",
    "jest",
    "vitest",
    "eslint",
    "python",
    "python3",
    "pytest",
    "tox",
    "uv",
    "poetry",
    "go",
    "gradle",
    "gradlew",
    "mvn",
    "mvnw",
    "flutter",
    "dart",
    "swift",
    "xcodebuild",
    "dotnet",
    "bundle",
    "rake",
    "rspec",
    "ruby",
    "php",
    "phpunit",
    "composer",
    "mix",
    "ctest",
    "cmake",
    "ninja",
    "bazel",
    "docker",
    "terraform",
    "supabase",
    "sh",
    "bash",
];

pub fn check_in(line: &str) -> Option<String> {
    shell::piped(&shell::without_documents(line))?
        .into_iter()
        .filter(|(_, is_fed)| !is_fed)
        .find_map(|(part, _)| {
            let words: Vec<&str> = part
                .split_whitespace()
                .skip_while(|word| {
                    word.contains('=') || matches!(*word, "env" | "time" | "command")
                })
                .take_while(|word| !word.contains('>'))
                .collect();
            let program = words.first()?.rsplit(['/', '\\']).next()?;
            // A program written on the spot is a question, not a check that someone runs again.
            if words[1..]
                .iter()
                .take(3)
                .any(|word| matches!(*word, "-c" | "-e" | "-"))
            {
                return None;
            }
            let is_one = CHECKERS.contains(&program) || words[0].ends_with(".sh");
            is_one.then(|| one_line(&words.join(" "), KEY))
        })
}

/// What follows the program may hold a password that looks like any other word.
pub fn known_by(command: &str) -> String {
    let is_told = |word: &&str| !word.starts_with('-') && !word.contains('=');
    let mut words = command.split_whitespace();
    let program = words.next().unwrap_or_default();
    let mut known = vec![program];
    known.extend(words.next().filter(is_told));
    if known.last() == Some(&"run") {
        known.extend(words.next().filter(is_told));
    }
    known.join(" ")
}

/// Whether a check that ended well says in its output that it did not: at the end of a pipe the
/// agent is told how the last program ended, and some agents are not told at all.
pub fn says_it_failed(output: &str) -> bool {
    output.lines().map(str::trim_start).any(|line| {
        let starts = [
            "FAILED",
            "FAIL ",
            "FAIL\t",
            "make: ***",
            "error:",
            "error[",
            "npm ERR!",
            "npm error",
            "Traceback (most",
            "--- FAIL",
        ];
        let has = ["test result: FAILED", "panicked at", "BUILD FAILED"];
        starts.iter().any(|start| line.starts_with(start))
            || has.iter().any(|words| line.contains(words))
            || line.contains(": can't open file ")
            || line.trim_end().ends_with(": command not found")
            || line
                .strip_prefix("Exit code: ")
                .or_else(|| line.strip_prefix("Exit code "))
                .is_some_and(|code| code.trim() != "0")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_check_reads_the_same_however_it_is_called() {
        for line in [
            "npm test",
            "cd app && npm test 2>&1 | tail -20",
            "CI=1 npm test > out.txt; echo $?",
            "time npm test",
            "ls dist || npm test",
            "npm test && git commit -m \"$(cat <<'EOF'\nDon't round\n\nmake it \"exact\"\nEOF\n)\"",
            "cat > a.js <<EOF\nmake(1)\nEOF\nnpm test",
            "# It doesn't take long\nnpm test",
        ] {
            assert_eq!(check_in(line).as_deref(), Some("npm test"), "{line}");
        }
        assert_eq!(
            check_in("./gradlew build").as_deref(),
            Some("./gradlew build")
        );
        for line in [
            "cat ~/.grok/log.jsonl | python3 -m json.tool | head",
            "ls -la",
            "git status",
            "cat package.json | grep npm",
            "python3 -I -c 'print(1)'",
            "",
        ] {
            assert_eq!(check_in(line), None, "{line}");
        }
    }

    #[test]
    fn what_is_only_said_to_a_program_is_no_check() {
        for line in [
            "git commit -m \"Fix the total; npm test passes\"",
            "git commit -m \"$(cat <<'EOF'\nRound refunds\n\nmake them go down to 10\nEOF\n)\"",
            "cat > check.sh <<'EOF'\n#!/bin/sh\ncargo test\nEOF",
        ] {
            assert_eq!(check_in(line), None, "{line}");
        }
    }

    #[test]
    fn a_failure_that_only_the_output_tells_of_is_seen() {
        assert!(says_it_failed("ran 3\nFAILED tests/pay.py::total\n"));
        assert!(says_it_failed("Exit code: 1\nOutput:"));
        assert!(says_it_failed("bash: line 1: pytest: command not found\n"));
        assert!(says_it_failed(
            "python3: can't open file '/shop/bad.py': [Errno 2] No such file or directory"
        ));
        assert!(!says_it_failed("Exit code: 0\nran, no error: fine"));
        assert!(!says_it_failed("0 failed, 12 passed"));
    }
}
