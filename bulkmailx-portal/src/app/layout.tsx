import type { Metadata } from 'next';
import { Inter } from 'next/font/google';
import './globals.css';
import { AuthProvider } from '@/contexts/AuthContext';
import { BrandingProvider } from '@/contexts/BrandingContext';

const inter = Inter({ subsets: ['latin'] });

export const metadata: Metadata = {
  title: 'BulkMailX - Organization Portal',
  description: 'Professional email marketing platform for organizations',
  keywords: 'email marketing, campaigns, bulk email, organizations',
};

export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en">
      <body className={`${inter.className} antialiased`} suppressHydrationWarning>
        <AuthProvider>
          <BrandingProvider>
            {children}
          </BrandingProvider>
        </AuthProvider>
      </body>
    </html>
  );
}