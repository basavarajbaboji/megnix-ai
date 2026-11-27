using System;
using System.IO;
using System.Text;
using System.Speech.Recognition;

namespace WindowsNativeSTT
{
    class Program
    {
        static void Main(string[] args)
        {
            if (args.Length == 0)
            {
                Console.Error.WriteLine("Usage: windows_stt.exe <wav_file> [language_culture]");
                return;
            }

            string wavPath = args[0];
            if (!File.Exists(wavPath))
            {
                Console.Error.WriteLine("File not found: " + wavPath);
                return;
            }

            try
            {
                string cultureName = args.Length > 1 ? args[1] : null;
                RecognizerInfo selectedInfo = null;

                if (!string.IsNullOrEmpty(cultureName))
                {
                    foreach (RecognizerInfo ri in SpeechRecognitionEngine.InstalledRecognizers())
                    {
                        if (ri.Culture.Name.Equals(cultureName, StringComparison.OrdinalIgnoreCase))
                        {
                            selectedInfo = ri;
                            break;
                        }
                    }
                }

                if (selectedInfo == null)
                {
                    foreach (RecognizerInfo ri in SpeechRecognitionEngine.InstalledRecognizers())
                    {
                        if (ri.Culture.Name.StartsWith("en", StringComparison.OrdinalIgnoreCase))
                        {
                            selectedInfo = ri;
                            break;
                        }
                    }
                }

                using (SpeechRecognitionEngine engine = selectedInfo != null 
                    ? new SpeechRecognitionEngine(selectedInfo) 
                    : new SpeechRecognitionEngine())
                {
                    DictationGrammar grammar = new DictationGrammar();
                    engine.LoadGrammar(grammar);

                    engine.SetInputToWaveFile(wavPath);

                    StringBuilder sb = new StringBuilder();

                    // Loop through ALL phrases in the audio file until end of stream
                    while (true)
                    {
                        try
                        {
                            RecognitionResult result = engine.Recognize(TimeSpan.FromSeconds(30));
                            if (result == null)
                            {
                                break;
                            }

                            if (!string.IsNullOrEmpty(result.Text))
                            {
                                string part = result.Text.Trim();
                                if (part.Length > 0)
                                {
                                    if (sb.Length > 0)
                                    {
                                        sb.Append(" ");
                                    }
                                    sb.Append(part);
                                }
                            }
                        }
                        catch
                        {
                            break;
                        }
                    }

                    string fullText = sb.ToString().Trim();
                    if (!string.IsNullOrEmpty(fullText))
                    {
                        Console.WriteLine(fullText);
                    }
                }
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine("STT error: " + ex.Message);
            }
        }
    }
}
