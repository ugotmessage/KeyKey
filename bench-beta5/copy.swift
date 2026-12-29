import Foundation
import FoundationModels

if #available(macOS 26, *) {
    let model = SystemLanguageModel.default
    print(model.availability, model.supportsLocale(Locale(identifier:"zh-Hant-TW")))
    guard model.isAvailable else {exit(1)}
    while let line = readLine() {
        let session = LanguageModelSession(model: model, instructions: "你是繁體中文校對員。以下兩句只有一個詞不同。請依據前後文修正同音錯字，完整抄寫最合理的一句，不要加上編號或解釋。")
        let start = Date()
        do {
            let result = try await session.respond(to: line.replacingOccurrences(of:" B ",with:"\n").dropFirst(2).description, options: GenerationOptions(sampling: .greedy, maximumResponseTokens: 32))
            print(result.content.trimmingCharacters(in:.whitespacesAndNewlines), Int(Date().timeIntervalSince(start)*1000))
        } catch { print("error",error) }
    }
}
