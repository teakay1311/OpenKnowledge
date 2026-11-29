import {describe,it,expect} from 'vitest';
import {buildSlidePayload,slideMarkdownOf} from '../../src/lib/content/payloads';
describe('REG-B04 lossless S-T06 edit',()=>{
 it('keeps original headers, empty middle/end cells and Unicode',()=>{
  const p={template_id:'S-T06',title:'Bảng',columns:['Khái niệm','Ưu điểm','Nhược điểm'],rows:[['A','','C'],['Định nghĩa','Có','']]};
  expect(buildSlidePayload('S-T06',p.title,slideMarkdownOf(p))).toEqual(p);
 });
 it('roundtrips escaped pipes, backslashes and newlines without changing columns',()=>{
  const p={template_id:'S-T06',title:'Bảng',columns:['A|B','Path'],rows:[['x|y','C:\\folder'],['dòng\nhai','']]};
  expect(buildSlidePayload('S-T06',p.title,slideMarkdownOf(p))).toEqual(p);
 });
 it('keeps legacy headerless table creation',()=>{
  expect(buildSlidePayload('S-T06','Table','A | B')).toMatchObject({columns:['Nội dung','Ghi chú'],rows:[['A','B']]});
 });
});
import {buildGamePayload} from '../../src/lib/content/payloads';
it.each(['G-T01','G-T02'])('REG-P10 %s rejects malformed rows without dropping input',template=>{
 expect(()=>buildGamePayload(template,'A | B\nmissing separator\nC | D')).toThrow();
 expect(()=>buildGamePayload(template,'A | | lost\nC | D')).toThrow();
});
it('REG-B11 untouched summary points preserve their dependency references',()=>{
 const p={template_id:'S-T08',title:'Summary',key_points:[{id:'original-point',text:'Ý chính',dependency_refs:['knowledge']}],application_note:'Ghi chú'};
 expect(buildSlidePayload('S-T08','Renamed',slideMarkdownOf(p),'Ghi chú',p)).toEqual({...p,title:'Renamed'});
});

it('REG-B04 keeps escaped line breaks in untouched table cells after another cell is edited', () => {
  const table = {
    template_id: 'S-T06', title: 'Bảng', columns: ['Nội dung','Ghi chú','Kết luận'],
    rows: [['\r\nDòng một\n', 'Đầu | cuối', ''], ['  Dòng hai\t', 'C:\\folder', 'Giá trị cũ']],
  };
  const updated = slideMarkdownOf(table).replace('Giá trị cũ', 'Giá trị mới');
  expect(buildSlidePayload('S-T06', table.title, updated, undefined, table)).toEqual({
    ...table, rows: [table.rows[0], ['  Dòng hai\t', 'C:\\folder', 'Giá trị mới']],
  });
});

it('REG-B04 detects an unescaped closing delimiter after an escaped backslash', () => {
  const markdown = '| A | B |\n| --- | --- |\n| x | path\\\\|';
  expect(buildSlidePayload('S-T06','Table',markdown).rows).toEqual([['x','path\\']]);
});
