import { useEffect, useState } from 'preact/hooks';
import type { Signer } from '../lib/network';
import { About } from './About';
import { Create } from './Create';
import { Film } from './Film';
import { Headline } from './Headline';
import { Shared } from './Shared';
import { Wallets } from './Wallets';
import { loadWorld, shortAddress, type World } from './world';

const HEADLINES = {
  film: {
    title: 'The spreadsheet pays everyone itself',
    about:
      'Five people sign one Excel file. A contract on Stellar opens it, calculates it again and sends each of them their share. Change a cell, and the people it touches have to sign.',
  },
  create: {
    title: 'Bring your own spreadsheet',
    about: 'Keep Excel, LibreOffice or Google Sheets. The contract reads the .xlsx file as it is.',
  },
};

type Route = { page: 'film' } | { page: 'create' } | { page: 'shared'; address: string };

function readRoute(): Route {
  const path = location.hash.replace(/^#\/?/, '');
  if (/^C[A-Z2-7]{55}$/.test(path)) return { page: 'shared', address: path };
  return path === 'new' ? { page: 'create' } : { page: 'film' };
}

export function App() {
  const [world, setWorld] = useState<World | null>(null);
  const [broken, setBroken] = useState(false);
  const [route, setRoute] = useState(readRoute);
  const [wallet, setWallet] = useState<Signer | null>(null);
  const [asking, setAsking] = useState<{ answer: (signer: Signer | null) => void } | null>(null);

  useEffect(() => {
    loadWorld().then(setWorld, (error) => {
      console.error(error);
      setBroken(true);
    });
    const onHash = () => {
      setRoute(readRoute());
      window.scrollTo(0, 0);
    };
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  }, []);

  const connect = () =>
    new Promise<Signer | null>((resolve) => {
      const answer = (signer: Signer | null) => {
        setAsking(null);
        if (signer) setWallet(signer);
        resolve(signer);
      };
      setAsking({ answer });
    });

  return (
    <>
      <header class="top">
        <a class="brand" href="#/">
          <img src="./icon.svg" alt="" width="28" height="28" />
          Live Schedule
        </a>
        <nav>
          <a href="#/" aria-current={route.page === 'film' ? 'page' : undefined}>
            The film
          </a>
          <a href="#/new" aria-current={route.page === 'create' ? 'page' : undefined}>
            Your own file
          </a>
        </nav>
        {wallet ? (
          <button onClick={() => setWallet(null)} title="Disconnect">
            {shortAddress(wallet.address)}
          </button>
        ) : (
          <button onClick={connect}>Connect a wallet</button>
        )}
      </header>
      <main>
        {route.page !== 'shared' && <Headline {...HEADLINES[route.page]} />}
        {broken && <p class="problem">This page could not load its files. Is `npm start` still running?</p>}
        {!world && !broken && <div class="desk loading" />}
        {world && route.page === 'film' && <Film world={world} />}
        {world && route.page === 'create' && <Create world={world} wallet={wallet} onWallet={connect} />}
        {world && route.page === 'shared' && (
          <Shared key={route.address} world={world} address={route.address} wallet={wallet} />
        )}
      </main>
      <About />
      {asking && <Wallets onAnswer={asking.answer} />}
    </>
  );
}
