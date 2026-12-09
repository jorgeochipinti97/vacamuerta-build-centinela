import type { Metadata } from "next";
import { Geist, Geist_Mono } from "next/font/google";
import "./globals.css";

const geistSans = Geist({
  variable: "--font-geist-sans",
  subsets: ["latin"],
});

const geistMono = Geist_Mono({
  variable: "--font-geist-mono",
  subsets: ["latin"],
});

export const metadata: Metadata = {
  title: "NexoCert · Conciliador N-a-N Vaca Muerta",
  description:
    "Conciliación determinista de certificaciones, partes diarios y standby con Grafos, MCP y WhatsApp",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="es" className={`${geistSans.variable} ${geistMono.variable}`}>
      <body className="antialiased bg-black text-neutral-100 font-sans selection:bg-white selection:text-black">
        {children}
      </body>
    </html>
  );
}
