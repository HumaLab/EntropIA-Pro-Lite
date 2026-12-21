import { describe, expect, it } from 'vitest'
import {
  parseCsv,
  parseSocialFiles,
  readSocialThread,
  UnknownSocialFormatError,
  wellFormedThreads,
} from './social-import'

const json = (name: string, value: unknown) => ({ name, text: JSON.stringify(value) })

describe('parseSocialFiles', () => {
  it('joins a pulso pair and keeps only the commented posts, replies after their parent', () => {
    const posts = {
      p1: {
        post_id: 'p1',
        url: 'https://www.facebook.com/0223com/posts/1',
        fecha: '2026-08-27 20:42:44',
        pagina: '0223com',
        nota_titulo: 'Rompieron alambrado',
        nota_url: 'https://www.0223.com.ar/nota/1',
        reacciones: 9,
      },
      p2: { post_id: 'p2', url: 'https://www.facebook.com/0223com/posts/2', pagina: '0223com' },
    }
    const comments = {
      c2: {
        comment_id: 'c2',
        post_id: 'p1',
        texto: 'Coincido',
        autor: 'Beto',
        fecha: '2026-08-27 21:30:00',
        padre_id: 'c1',
        reacciones: 0,
      },
      c3: {
        comment_id: 'c3',
        post_id: 'p1',
        texto: 'Otro',
        autor: 'Caro',
        fecha: '2026-08-27 21:10:00',
      },
      c1: {
        comment_id: 'c1',
        post_id: 'p1',
        texto: 'Que vergüenza 👏',
        autor: 'Ana',
        fecha: '2026-08-27 21:00:00',
        reacciones: 14,
      },
      c4: { comment_id: 'c4', post_id: 'p1', texto: '', autor: 'Vacío', fecha: '2026-08-28' },
    }

    const threads = parseSocialFiles([
      json('comentarios.json', comments),
      json('publicaciones.json', posts),
    ])

    expect(threads).toHaveLength(1)
    const [thread] = threads
    expect(thread).toMatchObject({
      key: 'facebook:p1',
      platform: 'facebook',
      source: 'pulso',
      title: 'Rompieron alambrado',
      author: '0223com',
      linkedUrl: 'https://www.0223.com.ar/nota/1',
      reactions: 9,
    })
    expect(thread!.comments.map((c) => [c.author, c.replyTo])).toEqual([
      ['Ana', null],
      ['Beto', 'Ana'],
      ['Caro', null],
    ])
    expect(thread!.comments[0]!.text).toBe('Que vergüenza 👏')
  })

  it('reads Instagram from the pulso pair by its links', () => {
    const threads = parseSocialFiles([
      json('publicaciones.json', {
        DH: {
          post_id: 'DH',
          url: 'https://www.instagram.com/p/DH/',
          texto: 'A 2 años del intento\n\nHoy se cumplen',
          pagina: 'concejal',
        },
      }),
      json('comentarios.json', {
        c1: {
          comment_id: 'c1',
          post_id: 'DH',
          texto: 'No duerman',
          autor: 'joa',
          autor_nombre: 'Joaquín',
          padre_id: null,
        },
      }),
    ])
    expect(threads[0]).toMatchObject({
      key: 'instagram:DH',
      platform: 'instagram',
      title: 'A 2 años del intento',
    })
    expect(threads[0]!.comments[0]!.author).toBe('Joaquín')
  })

  it('reads the FB Comment Scraper export', () => {
    const threads = parseSocialFiles([
      json('scraper.json', {
        posts: [
          {
            url: 'https://www.facebook.com/diario/posts/9',
            post: { autor: 'Diario', texto: 'Nota del día', link_nota: 'https://diario.com/n' },
            comments: [
              { autor: 'Ana', texto: 'Bien', fecha: 'ayer', reacciones: 2 },
              { autor: 'Beto', texto: 'Mal', es_respuesta: true, responde_a: 'Ana' },
              { autor: 'Nadie', texto: '   ' },
            ],
          },
        ],
      }),
    ])
    expect(threads[0]).toMatchObject({
      key: 'facebook:https://www.facebook.com/diario/posts/9',
      title: 'Nota del día',
      linkedUrl: 'https://diario.com/n',
    })
    expect(threads[0]!.comments.map((c) => c.replyTo)).toEqual([null, 'Ana'])
  })

  it('reads an X archive and nests replies under the tweet they answer', () => {
    const archive = `window.YTD.tweets.part0 = ${JSON.stringify([
      {
        tweet: {
          id_str: '1',
          full_text: 'Primer tweet',
          created_at: 'Wed Oct 10 20:19:24 +0000 2018',
          favorite_count: '5',
        },
      },
      { tweet: { id_str: '2', full_text: 'Respuesta', in_reply_to_status_id_str: '1' } },
      {
        tweet: {
          id_str: '3',
          full_text: 'Respuesta a la respuesta',
          in_reply_to_status_id_str: '2',
        },
      },
    ])}`
    const threads = parseSocialFiles([{ name: 'tweets.js', text: archive }])
    expect(threads).toHaveLength(1)
    expect(threads[0]).toMatchObject({ key: 'x:1', platform: 'x', reactions: 5 })
    expect(threads[0]!.published).toBe('2018-10-10T20:19:24.000Z')
    expect(threads[0]!.comments.map((c) => c.text)).toEqual([
      'Respuesta',
      'Respuesta a la respuesta',
    ])
  })

  it('groups a CSV by the note column, or keeps it as one document', () => {
    const csv = [
      'texto;autor;nota',
      '"Hola; ""che""";Ana;https://diario.com/n1',
      'Chau;Beto;https://diario.com/n1',
      'Otra;Caro;https://diario.com/n2',
    ].join('\n')
    const threads = parseSocialFiles([{ name: 'comentarios.csv', text: csv }])
    expect(threads.map((t) => [t.title, t.comments.length, t.platform])).toEqual([
      ['https://diario.com/n1', 2, 'web'],
      ['https://diario.com/n2', 1, 'web'],
    ])
    expect(threads[0]!.comments[0]!.text).toBe('Hola; "che"')

    const single = parseSocialFiles([{ name: 'sueltos.csv', text: 'text,author\nuno,a\ndos,b' }])
    expect(single).toHaveLength(1)
    expect(single[0]!.title).toBe('sueltos')
  })

  it('names the file it cannot read', () => {
    expect(() => parseSocialFiles([json('otra.json', { hola: 1 })])).toThrow(
      UnknownSocialFormatError
    )
    expect(() => parseSocialFiles([{ name: 'x.csv', text: 'a,b\n1,2' }])).toThrow(
      UnknownSocialFormatError
    )
  })
})

describe('parseCsv', () => {
  it('keeps line breaks inside quotes', () => {
    expect(parseCsv('a,b\r\n"x\ny",z\r\n')).toEqual([
      ['a', 'b'],
      ['x\ny', 'z'],
    ])
  })
})

describe('readSocialThread', () => {
  it('reads who wrote each comment back from the item metadata', () => {
    const metadata = JSON.stringify({
      __entropia_social: {
        version: 1,
        platform: 'facebook',
        author: '0223com',
        reactions: 9,
        comments: [
          { page: 2, author: 'Ana', reactions: 3 },
          { page: 3, author: 'Beto', replyTo: 'Ana' },
        ],
      },
    })
    const thread = readSocialThread(metadata)
    expect(thread?.platform).toBe('facebook')
    expect(thread?.comments.map((c) => [c.page, c.author, c.replyTo])).toEqual([
      [2, 'Ana', null],
      [3, 'Beto', 'Ana'],
    ])
  })

  it('is null for an item that is not a thread', () => {
    expect(readSocialThread(JSON.stringify({ autor: 'x' }))).toBeNull()
    expect(readSocialThread('{roto')).toBeNull()
    expect(readSocialThread(null)).toBeNull()
  })
})

describe('wellFormedThreads', () => {
  it('replaces half an emoji and keeps whole ones', () => {
    const half = '😀'.slice(0, 1)
    const thread = {
      key: 'k',
      platform: 'x',
      source: 's',
      title: `corte${half}`,
      author: null,
      published: null,
      url: null,
      linkedUrl: null,
      reactions: null,
      text: 'bien 😀',
      comments: [
        {
          id: null,
          author: half,
          published: null,
          reactions: 2,
          replyTo: null,
          url: null,
          text: `${'😀'.slice(1)}x`,
        },
      ],
    }
    const clean = wellFormedThreads([thread])[0]!
    expect(clean.title).toBe('corte\uFFFD')
    expect(clean.text).toBe('bien 😀')
    expect(clean.comments[0]).toMatchObject({ author: '\uFFFD', text: '\uFFFDx', reactions: 2 })
  })
})
