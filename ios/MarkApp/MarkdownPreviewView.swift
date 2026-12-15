import SwiftUI

/// Renders Markdown notes in Preview mode with headings, lists, interactive task checkboxes,
/// code blocks, tags, wiki-links, and styled LaTeX blocks (`$$...$$` / `$...$`).
struct MarkdownPreviewView: View {
    let text: String
    let fontSize: Double
    let onToggleTask: (UInt32) -> Void

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                ForEach(Array(parseBlocks().enumerated()), id: \.offset) { _, block in
                    blockView(block)
                }
            }
            .frame(maxWidth: 740, alignment: .leading)
            .padding(.horizontal, 20)
            .padding(.vertical, 24)
            .frame(maxWidth: .infinity)
        }
        .background(MarkTheme.bg(scheme))
    }

    private enum Block {
        case heading(level: Int, text: String)
        case paragraph(String)
        case code(lang: String, content: String)
        case math(String)
        case quote(String)
        case task(line: UInt32, checked: Bool, text: String)
        case bullet(String)
        case rule
    }

    private func parseBlocks() -> [Block] {
        var blocks: [Block] = []
        let lines = text.components(separatedBy: "\n")
        var i = 0
        while i < lines.count {
            let line = lines[i]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty {
                i += 1
                continue
            }
            if trimmed.hasPrefix("```") {
                let lang = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
                var codeLines: [String] = []
                i += 1
                while i < lines.count && !lines[i].trimmingCharacters(in: .whitespaces).hasPrefix("```") {
                    codeLines.append(lines[i])
                    i += 1
                }
                if i < lines.count { i += 1 }
                blocks.append(.code(lang: lang, content: codeLines.joined(separator: "\n")))
                continue
            }
            if trimmed.hasPrefix("$$") {
                if trimmed.count > 4 && trimmed.hasSuffix("$$") {
                    let inner = String(trimmed.dropFirst(2).dropLast(2)).trimmingCharacters(in: .whitespaces)
                    blocks.append(.math(inner))
                    i += 1
                    continue
                }
                var mathLines: [String] = []
                i += 1
                while i < lines.count && !lines[i].trimmingCharacters(in: .whitespaces).hasPrefix("$$") {
                    mathLines.append(lines[i])
                    i += 1
                }
                if i < lines.count { i += 1 }
                blocks.append(.math(mathLines.joined(separator: "\n")))
                continue
            }
            if trimmed == "---" || trimmed == "***" {
                blocks.append(.rule)
                i += 1
                continue
            }
            if trimmed.hasPrefix("#") {
                let level = trimmed.prefix(while: { $0 == "#" }).count
                if level <= 6, trimmed.dropFirst(level).first == " " {
                    let title = String(trimmed.dropFirst(level + 1))
                    blocks.append(.heading(level: level, text: title))
                    i += 1
                    continue
                }
            }
            if trimmed.hasPrefix("- [ ] ") || trimmed.hasPrefix("- [x] ") || trimmed.hasPrefix("- [X] ") {
                let checked = !trimmed.hasPrefix("- [ ] ")
                let body = String(trimmed.dropFirst(6))
                blocks.append(.task(line: UInt32(i), checked: checked, text: body))
                i += 1
                continue
            }
            if trimmed.hasPrefix("- ") || trimmed.hasPrefix("* ") {
                blocks.append(.bullet(String(trimmed.dropFirst(2))))
                i += 1
                continue
            }
            if trimmed.hasPrefix("> ") {
                blocks.append(.quote(String(trimmed.dropFirst(2))))
                i += 1
                continue
            }
            blocks.append(.paragraph(line))
            i += 1
        }
        return blocks
    }

    @ViewBuilder
    private func blockView(_ block: Block) -> some View {
        switch block {
        case .heading(let level, let title):
            Text(inlineMarkdown(title))
                .font(.system(size: headingSize(level), weight: .semibold, design: .serif))
                .foregroundStyle(MarkTheme.ink(scheme))
                .padding(.top, level == 1 ? 8 : 12)
        case .paragraph(let p):
            Text(inlineMarkdown(p))
                .font(.system(size: fontSize))
                .foregroundStyle(MarkTheme.ink(scheme))
                .lineSpacing(5)
        case .code(let lang, let content):
            VStack(alignment: .leading, spacing: 4) {
                if !lang.isEmpty {
                    Text(lang)
                        .font(.caption.monospaced())
                        .foregroundStyle(MarkTheme.mute(scheme))
                }
                ScrollView(.horizontal, showsIndicators: false) {
                    Text(content)
                        .font(.system(size: fontSize - 2, design: .monospaced))
                        .foregroundStyle(MarkTheme.ink2(scheme))
                }
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(MarkTheme.codeBg(scheme), in: RoundedRectangle(cornerRadius: 8))
        case .math(let formula):
            Text(prettifyLatex(formula))
                .font(.system(size: fontSize + 1, design: .serif))
                .italic()
                .foregroundStyle(MarkTheme.ink(scheme))
                .padding(.vertical, 10)
                .padding(.horizontal, 14)
                .frame(maxWidth: .infinity)
                .background(MarkTheme.soft(scheme).opacity(0.6), in: RoundedRectangle(cornerRadius: 8))
        case .quote(let q):
            HStack(spacing: 12) {
                RoundedRectangle(cornerRadius: 2)
                    .fill(MarkTheme.accent(scheme))
                    .frame(width: 3)
                Text(inlineMarkdown(q))
                    .font(.system(size: fontSize))
                    .italic()
                    .foregroundStyle(MarkTheme.ink2(scheme))
            }
            .padding(.vertical, 4)
        case .task(let line, let checked, let body):
            Button {
                onToggleTask(line)
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Image(systemName: checked ? "checkmark.square.fill" : "square")
                        .foregroundStyle(checked ? MarkTheme.accent(scheme) : MarkTheme.mute(scheme))
                    Text(inlineMarkdown(body))
                        .font(.system(size: fontSize))
                        .strikethrough(checked)
                        .foregroundStyle(checked ? MarkTheme.mute(scheme) : MarkTheme.ink(scheme))
                }
            }
            .buttonStyle(.plain)
        case .bullet(let item):
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text("•").foregroundStyle(MarkTheme.accent(scheme))
                Text(inlineMarkdown(item))
                    .font(.system(size: fontSize))
                    .foregroundStyle(MarkTheme.ink(scheme))
            }
        case .rule:
            Divider().overlay(MarkTheme.line(scheme)).padding(.vertical, 6)
        }
    }

    private func headingSize(_ level: Int) -> CGFloat {
        switch level {
        case 1: return CGFloat(fontSize + 12)
        case 2: return CGFloat(fontSize + 7)
        case 3: return CGFloat(fontSize + 4)
        default: return CGFloat(fontSize + 2)
        }
    }

    private func inlineMarkdown(_ raw: String) -> AttributedString {
        let withMath = replaceInlineMath(raw)
        if let attr = try? AttributedString(markdown: withMath, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)) {
            return attr
        }
        return AttributedString(withMath)
    }

    private func replaceInlineMath(_ raw: String) -> String {
        var result = ""
        var i = raw.startIndex
        while i < raw.endIndex {
            if raw[i] == "$" {
                let next = raw.index(after: i)
                if next < raw.endIndex, raw[next] != "$",
                   let end = raw[next...].firstIndex(of: "$") {
                    let expr = String(raw[next..<end])
                    result.append(prettifyLatex(expr))
                    i = raw.index(after: end)
                    continue
                }
            }
            result.append(raw[i])
            i = raw.index(after: i)
        }
        return result
    }

    private func prettifyLatex(_ s: String) -> String {
        var out = s
        let map: [(String, String)] = [
            ("\\alpha", "α"), ("\\beta", "β"), ("\\gamma", "γ"), ("\\delta", "δ"),
            ("\\epsilon", "ε"), ("\\theta", "θ"), ("\\lambda", "λ"), ("\\mu", "μ"),
            ("\\pi", "π"), ("\\sigma", "σ"), ("\\omega", "ω"), ("\\Omega", "Ω"),
            ("\\Delta", "Δ"), ("\\Sigma", "Σ"), ("\\sum", "∑"), ("\\int", "∫"),
            ("\\infty", "∞"), ("\\pm", "±"), ("\\times", "×"), ("\\cdot", "·"),
            ("\\leq", "≤"), ("\\geq", "≥"), ("\\neq", "≠"), ("\\approx", "≈"),
            ("\\rightarrow", "→"), ("\\to", "→"), ("\\sqrt", "√"),
            ("^2", "²"), ("^3", "³"), ("^n", "ⁿ"),
        ]
        for (k, v) in map {
            out = out.replacingOccurrences(of: k, with: v)
        }
        return out
    }
}
